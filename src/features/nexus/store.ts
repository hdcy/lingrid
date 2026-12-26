import { computed, ref, watch } from 'vue';
import { defineStore } from 'pinia';
import { normalizeError, onDesktopEvent, type AppError } from '../../shared/ipc.ts';
import { useGameStore } from '../game/store.ts';
import { useModsStore } from '../mods/store.ts';
import { nexusApi } from './api.ts';
import type { NexusModSummary } from './types.ts';

/** Event the backend emits when the system hands it an `nxm://` link. */
const NXM_EVENT = 'nxm://received';

export const useNexusStore = defineStore('nexus', () => {
  const game = useGameStore();
  const mods = useModsStore();
  const results = ref<NexusModSummary[]>([]);
  const activity = ref<'search' | 'key' | 'install' | null>(null);
  const busy = computed(() => activity.value !== null);
  const error = ref<AppError | null>(null);
  /** Whether a search has been run, so the empty state is not shown too early. */
  const searched = ref(false);
  /** Whether a Nexus API key is stored; downloading needs one. */
  const hasKey = ref(false);
  /** i18n key of the last successful action. */
  const notice = ref<string | null>(null);
  /** Mods created by the last nxm install. */
  const installed = ref<string[]>([]);
  // Keep links in memory only. A queued link must never follow a change of game.
  const incoming = ref<{ url: string; path: string | null }[]>([]);
  let activeLink: string | null = null;

  async function search(query: string) {
    if (busy.value) return;
    activity.value = 'search';
    error.value = null;
    try {
      results.value = await nexusApi.search(query.trim());
      searched.value = true;
    } catch (cause) { error.value = normalizeError(cause); }
    finally { activity.value = null; }
  }

  let reading = Promise.resolve();
  function receiveLinks(): Promise<void> {
    const path = game.selectedPath;
    reading = reading.then(async () => {
      for (const url of await nexusApi.takeLinks()) {
        if (activeLink !== url && !incoming.value.some(item => item.url === url)) {
          incoming.value.push({ url, path });
        }
      }
    }).catch(cause => { error.value = normalizeError(cause); });
    return reading;
  }

  let listening: Promise<void> | null = null;
  function ensureListening(): Promise<void> {
    listening ??= onDesktopEvent(NXM_EVENT, receiveLinks, receiveLinks)
      .catch(cause => { listening = null; error.value = normalizeError(cause); });
    return listening;
  }

  watch(() => game.selectedPath, () => {
    installed.value = [];
    if (notice.value === 'nexus.installedNotice') notice.value = null;
  });

  watch([() => incoming.value.length, busy, () => game.selectedPath, () => game.busy], () => {
    if (!incoming.value.length || game.busy) return;
    const path = game.selectedPath;
    if (path) {
      for (const item of incoming.value) item.path ??= path;
    }
    if (busy.value) return;
    if (!path) {
      error.value = { code: 'nexusNeedsGame' };
      return;
    }
    const index = incoming.value.findIndex(item => item.path === path);
    if (index < 0) {
      error.value = { code: 'nexusPendingGame', detail: incoming.value[0]!.path };
      return;
    }
    const [item] = incoming.value.splice(index, 1);
    void install(path, item!.url);
  });

  /** Check for a stored key; called when the Nexus pages open. */
  async function loadKeyStatus() {
    try { hasKey.value = await nexusApi.keyStatus(); }
    catch (cause) { error.value = normalizeError(cause); }
  }

  /** Save the Nexus API key; an empty value clears it. */
  async function saveKey(key: string) {
    if (busy.value) return;
    activity.value = 'key';
    error.value = null;
    notice.value = null;
    try {
      await nexusApi.setKey(key);
      hasKey.value = await nexusApi.keyStatus();
      notice.value = hasKey.value ? 'nexus.keySaved' : 'nexus.keyCleared';
    } catch (cause) { error.value = normalizeError(cause); }
    finally { activity.value = null; }
  }

  /** Install a mod from an `nxm://` link the Nexus website handed out. */
  async function install(path: string, url: string) {
    if (busy.value || game.selectedPath !== path) return;
    activity.value = 'install';
    activeLink = url.trim();
    error.value = null;
    notice.value = null;
    try {
      const report = await nexusApi.installFromNxm(path, activeLink);
      if (game.selectedPath === path) {
        installed.value = report.folders;
        notice.value = 'nexus.installedNotice';
      }
      await mods.changed(path);
    } catch (cause) {
      if (game.selectedPath === path) error.value = normalizeError(cause);
    } finally {
      activeLink = null;
      activity.value = null;
    }
  }

  return {
    results, busy, activity, error, searched, hasKey, notice, installed,
    search, ensureListening, loadKeyStatus, saveKey, install,
  };
});
