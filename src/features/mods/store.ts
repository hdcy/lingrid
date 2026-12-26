import { computed, ref, watch } from 'vue';
import { defineStore } from 'pinia';
import { normalizeError, type AppError } from '../../shared/ipc.ts';
import { preferenceError, readPreference, writePreference } from '../../shared/preferences.ts';
import { smapiApi } from '../smapi/api.ts';
import { modsApi } from './api.ts';
import type { InstalledMod, ModUpdate } from './types.ts';

type ModRow = InstalledMod & { update?: ModUpdate };
type Lookup = { mod: ModRow; copies: ModRow[] };
const AUTO_CHECK = 'checkModUpdates.v1';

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
  /** Selection already loaded, so several pages can share one lookup. */
  const loadedFor = ref<string | null>(null);
  /** Set while the user confirms deleting a mod. */
  const confirmingRemove = ref<{ game: string; mod: InstalledMod } | null>(null);

  const enabled = computed(() => mods.value.filter(mod => mod.enabled));
  const disabled = computed(() => mods.value.filter(mod => !mod.enabled));
  const updatable = computed(() => mods.value.filter(mod => mod.update?.status === 'available'));
  const updateSummary = computed(() => {
    const counts = { available: 0, noUpdate: 0, unknown: 0, failed: 0 };
    for (const mod of mods.value) {
      if (!mod.update) return null;
      counts[mod.update.status]++;
    }
    return mods.value.length ? counts : null;
  });

  function reset() {
    mods.value = [];
    checking.value = false;
    updateError.value = null;
    error.value = null;
    notice.value = null;
    confirmingRemove.value = null;
  }

  // Each refresh supersedes all earlier reads, including A -> B -> A.
  let request = 0;
  async function refresh(path: string | null, force = false) {
    if (!force && path === loadedFor.value && !error.value) return;
    const ticket = ++request;
    loadedFor.value = path;
    reset();
    busy.value = !!path;
    if (!path) return;
    try {
      const rows = await modsApi.list(path);
      if (ticket === request) mods.value = rows;
    } catch (cause) {
      if (ticket === request) error.value = normalizeError(cause);
    } finally {
      if (ticket === request) busy.value = false;
    }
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

  async function mutate(path: string, message: string, action: () => Promise<void | false>) {
    if (busy.value || path !== loadedFor.value) return;
    const ticket = request;
    busy.value = true;
    error.value = null;
    notice.value = null;
    cancelRemove();
    try {
      if (await action() === false) return;
      if (ticket !== request) {
        // A later scan might have completed before this write did.
        await changed(path);
        return;
      }
      const reload = refresh(path, true);
      notice.value = message;
      await reload;
    } catch (cause) {
      if (ticket === request) error.value = normalizeError(cause);
    } finally {
      if (ticket === request) busy.value = false;
    }
  }

  async function setEnabled(path: string, mod: InstalledMod, isEnabled: boolean) {
    if (!mods.value.includes(mod) || mod.manifestMissing || mod.disabledByParent) return;
    const message = isEnabled ? 'mods.enabledNotice' : 'mods.disabledNotice';
    await mutate(path, message, () => modsApi.setEnabled(path, mod, isEnabled));
  }

  function askRemove(path: string | null, mod: InstalledMod) {
    if (path && path === loadedFor.value && mods.value.includes(mod)) {
      confirmingRemove.value = { game: path, mod };
    }
  }

  function cancelRemove() {
    confirmingRemove.value = null;
  }

  async function remove(path: string, mod: InstalledMod) {
    if (confirmingRemove.value?.game !== path || confirmingRemove.value.mod !== mod
        || !mods.value.includes(mod)) return;
    await mutate(path, 'mods.removedNotice', () => modsApi.remove(path, mod));
  }

  async function install(path: string) {
    const ticket = request;
    await mutate(path, 'mods.installedNotice', async () => {
      const archive = await modsApi.pickArchive();
      if (!archive || ticket !== request) return false;
      await modsApi.install(path, archive);
    });
  }

  return {
    mods, busy, error, notice, confirmingRemove, enabled, disabled,
    selectGame, checkUpdates, autoCheck, checking, updateError, updateSummary, updatable,
    refresh, changed, setEnabled, askRemove, cancelRemove, remove, install,
  };
});
