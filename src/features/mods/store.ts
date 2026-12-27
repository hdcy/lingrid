import { computed, ref, toRaw, watch } from 'vue';
import { defineStore } from 'pinia';
import { normalizeError, type AppError } from '../../shared/ipc.ts';
import { preferenceError, readPreference, writePreference } from '../../shared/preferences.ts';
import { smapiApi } from '../smapi/api.ts';
import { modsApi } from './api.ts';
import type { InstalledMod, InstalledModsReport, ModUpdate } from './types.ts';

export type ModRow = InstalledMod & { rowId: number; update?: ModUpdate };
type Lookup = { mod: ModRow; copies: ModRow[] };
const AUTO_CHECK = 'checkModUpdates.v1';

function sameList(a: string[], b: string[]) {
  return a.length === b.length && a.every((item, index) => item === b[index]);
}

function unchanged(previous: ModRow, row: InstalledMod) {
  return (Object.keys(row) as (keyof InstalledMod)[]).every(key => {
    const a = previous[key], b = row[key];
    return a === b || (Array.isArray(a) && Array.isArray(b) && sameList(a, b));
  });
}

// SMAPI returns a single result per ID. Separate copies may have different versions.
function* batches(rows: ModRow[]) {
  const versions = new Map<string, number>();
  const identical = new Map<string, Lookup>();
  const groups: Lookup[][] = [];
  for (const row of rows) {
    const id = row.uniqueId?.toLowerCase();
    if (!id || !row.version || row.manifestMissing) {
      row.update = { status: 'unknown' };
      continue;
    }
    const key = JSON.stringify([id, row.version, row.updateKeys]);
    const existing = identical.get(key);
    if (existing) {
      existing.copies.push(row);
      continue;
    }
    const lookup = { mod: row, copies: [row] };
    identical.set(key, lookup);
    const index = versions.get(id) ?? 0;
    (groups[index] ??= []).push(lookup);
    versions.set(id, index + 1);
  }
  for (const group of groups) {
    for (let i = 0; i < group.length; i += 100) yield group.slice(i, i + 100);
  }
}

export const useModsStore = defineStore('mods', () => {
  const mods = ref<ModRow[]>([]);
  const busy = ref(false);
  const checking = ref(false);
  const updateError = ref<AppError | null>(null);
  const saved = readPreference(AUTO_CHECK);
  const autoCheck = ref(saved === 'true' || (saved === null && !preferenceError.value));
  watch(autoCheck, enabled => writePreference(AUTO_CHECK, String(enabled)), { flush: 'sync' });
  const error = ref<AppError | null>(null);
  /** i18n key of the last successful action. */
  const notice = ref<string | null>(null);
  const installedFolders = ref<string[]>([]);
  const installing = ref(false);
  /** Selection already loaded, so several pages can share one lookup. */
  const loadedFor = ref<string | null>(null);
  /** Set while the user confirms deleting a mod. */
  const confirmingRemove = ref<{ game: string; mod: ModRow } | null>(null);

  const enabled = computed(() => mods.value.filter(mod => mod.enabled));
  const disabled = computed(() => mods.value.filter(mod => !mod.enabled));
  const disabledById = computed(() => {
    const index = new Map<string, ModRow[]>();
    for (const row of disabled.value) {
      if (!row.uniqueId || row.manifestMissing) continue;
      const key = row.uniqueId.toLowerCase();
      const copies = index.get(key);
      if (copies) copies.push(row);
      else index.set(key, [row]);
    }
    return index;
  });
  const resolvingDependency = ref<string | null>(null);
  const dependencyPages = ref(new Map<string, string | null>());
  const updatable = computed(() => mods.value.filter(mod => mod.update?.status === 'available'));
  const updateSummary = computed(() => {
    const counts = { available: 0, noUpdate: 0, unknown: 0, failed: 0 };
    for (const mod of mods.value) {
      if (!mod.update) return null;
      counts[mod.update.status]++;
    }
    return mods.value.length ? counts : null;
  });

  let nextRow = 0;
  function reconcile(rows: InstalledMod[], toggled?: InstalledMod) {
    const previous = new Map(mods.value.map(row => [row.path, toRaw(row)]));
    // Only follow a rename after our own successful toggle. Never merge two
    // copies by manifest ID or strip dots from other folders in the same group.
    if (toggled) {
      const old = previous.get(toggled.path);
      if (old) {
        const prefix = old.path.slice(0, -old.folder.length);
        const destination = (old.enabled ? prefix + '.' : prefix.replace(/\.+$/, '')) + old.folder;
        previous.delete(old.path);
        previous.set(destination, old);
      }
    }
    return rows.map(row => {
      const old = previous.get(row.path);
      previous.delete(row.path);
      if (!old || old.uniqueId !== row.uniqueId) return { ...row, rowId: ++nextRow };
      const keepUpdate = toggled && old.version === row.version && sameList(old.updateKeys, row.updateKeys);
      if ((!old.update || keepUpdate) && unchanged(old, row)) return old;
      const result: ModRow = { ...row, rowId: old.rowId };
      if (keepUpdate && old.update) result.update = old.update;
      return result;
    });
  }

  function reset() {
    resolvingDependency.value = null;
    dependencyPages.value = new Map();
    installing.value = false;
    installedFolders.value = [];
    checking.value = false;
    updateError.value = null;
    error.value = null;
    notice.value = null;
    confirmingRemove.value = null;
  }

  // Each refresh supersedes all earlier reads, including A -> B -> A.
  let request = 0;
  async function refresh(path: string | null, force = false, toggled?: InstalledMod) {
    if (!force && path === loadedFor.value && !error.value) return;
    const ticket = ++request;
    if (path !== loadedFor.value || !path) mods.value = [];
    loadedFor.value = path;
    reset();
    busy.value = !!path;
    if (!path) return;
    try {
      const rows = await modsApi.list(path);
      if (ticket === request) mods.value = reconcile(rows, toggled);
    } catch (cause) {
      if (ticket === request) {
        mods.value = [];
        error.value = normalizeError(cause);
      }
    } finally {
      if (ticket === request) busy.value = false;
    }
  }

  // Only an explicit click looks up a missing ID. A null result offers search,
  // while an obsolete or duplicate click must never launch a browser.
  async function findDependency(id: string) {
    if (busy.value || resolvingDependency.value || !mods.value.some(row => row.missingDependencies.includes(id))) return;
    const key = id.toLowerCase();
    if (dependencyPages.value.has(key)) return dependencyPages.value.get(key);
    const ticket = request;
    resolvingDependency.value = key;
    const page = await modsApi.dependencyPage(id).catch(() => undefined);
    if (ticket !== request) return;
    resolvingDependency.value = null;
    // Cache confirmed misses until the next scan, but allow retry after network errors.
    if (page !== undefined) dependencyPages.value.set(key, page);
    return page ?? null;
  }

  // Only the first selected game in this session triggers a background check.
  let started = false;
  function selectGame(path: string | null) {
    if (path && !started) {
      started = true;
      if (autoCheck.value) return scanAndCheck(path, true);
    }
    return refresh(path);
  }

  async function checkUpdates(path: string | null) {
    if (!path || path !== loadedFor.value || busy.value || checking.value) return;
    await scanAndCheck(path, false);
  }

  async function scanAndCheck(path: string, automatic: boolean) {
    // Manual installs outside Lingrid may have changed a version since the last scan.
    const scan = refresh(path, true);
    const ticket = request;
    const stale = () => ticket !== request || (automatic && !autoCheck.value);
    checking.value = true;
    try {
      await scan;
      if (stale()) return;
      let apiVersion: string | null | undefined;
      for (const batch of batches(mods.value)) {
        if (apiVersion === undefined) apiVersion = (await smapiApi.status(path)).version;
        if (stale()) return;
        const results = await modsApi.checkUpdates(batch.map(item => item.mod), apiVersion);
        if (stale()) return;
        if (results.length !== batch.length) throw { code: 'invalidResponse' };
        batch.forEach(({ copies }, i) => {
          for (const row of copies) row.update = results[i];
        });
      }
    } catch (cause) {
      if (stale()) return;
      updateError.value = normalizeError(cause);
      for (const row of mods.value) row.update ??= { status: 'failed' };
    } finally {
      if (ticket === request) checking.value = false;
    }
  }

  /** Nexus and SMAPI can change a list cached in another page. */
  async function changed(path: string) {
    if (path === loadedFor.value) await refresh(path, true);
  }

  async function mutate(path: string, message: string, action: () => Promise<void | false | InstalledModsReport>, toggled?: InstalledMod) {
    if (busy.value || path !== loadedFor.value) return;
    const ticket = request;
    busy.value = true;
    error.value = null;
    notice.value = null;
    installedFolders.value = [];
    cancelRemove();
    try {
      const result = await action();
      if (result === false) return;
      if (ticket !== request) {
        // A later scan might have completed before this write did.
        await changed(path);
        return;
      }
      const reload = refresh(path, true, toggled);
      if (result) installedFolders.value = result.folders;
      notice.value = message;
      await reload;
    } catch (cause) {
      if (ticket === request) error.value = normalizeError(cause);
    } finally {
      if (ticket === request) {
        installing.value = false;
        busy.value = false;
      }
    }
  }

  async function setEnabled(path: string, mod: ModRow, isEnabled: boolean) {
    if (!mods.value.includes(mod) || mod.manifestMissing || mod.disabledByParent) return;
    const message = isEnabled ? 'mods.enabledNotice' : 'mods.disabledNotice';
    await mutate(path, message, () => modsApi.setEnabled(path, mod, isEnabled), mod);
  }

  function askRemove(path: string | null, mod: ModRow) {
    if (!busy.value && path && path === loadedFor.value && mods.value.includes(mod)) {
      confirmingRemove.value = { game: path, mod };
    }
  }

  function cancelRemove() {
    confirmingRemove.value = null;
  }

  async function remove(path: string, mod: ModRow) {
    if (confirmingRemove.value?.game !== path || confirmingRemove.value.mod !== mod
        || !mods.value.includes(mod)) return;
    await mutate(path, 'mods.removedNotice', () => modsApi.remove(path, mod));
  }

  async function install(path: string) {
    const ticket = request;
    await mutate(path, 'mods.installedNotice', async () => {
      const archive = await modsApi.pickArchive();
      if (!archive || ticket !== request) return false;
      installing.value = true;
      return modsApi.install(path, archive);
    });
  }

  return {
    mods, busy, error, notice, installing, installedFolders, confirmingRemove, enabled, disabled,
    disabledById, resolvingDependency, dependencyPages, findDependency,
    selectGame, checkUpdates, autoCheck, checking, updateError, updateSummary, updatable,
    refresh, changed, setEnabled, askRemove, cancelRemove, remove, install,
  };
});
