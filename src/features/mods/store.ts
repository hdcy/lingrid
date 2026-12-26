import { computed, ref } from 'vue';
import { defineStore } from 'pinia';
import { normalizeError, type AppError } from '../../shared/ipc.ts';
import { modsApi } from './api.ts';
import type { InstalledMod } from './types.ts';

export const useModsStore = defineStore('mods', () => {
  const mods = ref<InstalledMod[]>([]);
  const busy = ref(false);
  const error = ref<AppError | null>(null);
  /** i18n key of the last successful action. */
  const notice = ref<string | null>(null);
  /** Selection already loaded, so several pages can share one lookup. */
  const loadedFor = ref<string | null>(null);
  /** Set while the user confirms deleting a mod. */
  const confirmingRemove = ref<{ game: string; mod: InstalledMod } | null>(null);

  const enabled = computed(() => mods.value.filter(mod => mod.enabled));
  const disabled = computed(() => mods.value.filter(mod => !mod.enabled));

  function reset() {
    mods.value = [];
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
    refresh, changed, setEnabled, askRemove, cancelRemove, remove, install,
  };
});
