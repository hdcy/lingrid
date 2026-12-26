import { ref, watch } from 'vue';
import { defineStore } from 'pinia';
import { isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { normalizeError, type AppError } from '../../shared/ipc.ts';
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
  const busy = ref(false);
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
    busy.value = true;
    error.value = null;
    try {
      results.value = await nexusApi.search(query.trim());
      searched.value = true;
    } catch (cause) { error.value = normalizeError(cause); }
    finally { busy.value = false; }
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
    if (!isTauri()) return Promise.resolve();
    // Subscribe before taking startup links so there is no gap in delivery.
    listening ??= listen(NXM_EVENT, () => { void receiveLinks(); })
      .then(receiveLinks)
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
    busy.value = true;
    error.value = null;
    notice.value = null;
    try {
      await nexusApi.setKey(key);
      await loadKeyStatus();
      notice.value = hasKey.value ? 'nexus.keySaved' : 'nexus.keyCleared';
    } catch (cause) { error.value = normalizeError(cause); }
    finally { busy.value = false; }
  }

  /** Install a mod from an `nxm://` link the Nexus website handed out. */
  async function install(path: string, url: string) {
    if (busy.value || game.selectedPath !== path) return;
    busy.value = true;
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
      busy.value = false;
    }
  }

  return {
    results, busy, error, searched, hasKey, notice, installed,
    search, ensureListening, loadKeyStatus, saveKey, install,
  };
});
