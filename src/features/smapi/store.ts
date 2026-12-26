import { computed, ref } from 'vue';
import { defineStore } from 'pinia';
import { isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { normalizeError, type AppError } from '../../shared/ipc.ts';
import { useModsStore } from '../mods/store.ts';
import { useGameStore } from '../game/store.ts';
import { smapiApi } from './api.ts';
import {
  decodeProgress,
  mergeProgress,
  type SmapiInstallOutcome,
  type SmapiJob,
  type SmapiLog,
  type SmapiRelease,
  type SmapiStatus,
  type SmapiUninstallReport,
} from './types.ts';

/** Event the backend emits while it works, so long operations stay observable. */
const PROGRESS_EVENT = 'smapi://progress';

export const useSmapiStore = defineStore('smapi', () => {
  const mods = useModsStore();
  const game = useGameStore();
  const status = ref<SmapiStatus | null>(null);
  const release = ref<SmapiRelease | null>(null);
  const outcome = ref<SmapiInstallOutcome | null>(null);
  const uninstallReport = ref<SmapiUninstallReport | null>(null);
  /** Steps reported by the running (or last) operation. */
  const steps = ref<SmapiJob[]>([]);
  /** The game's own SMAPI log, loaded on demand. */
  const log = ref<SmapiLog | null>(null);
  const logBusy = ref(false);
  const loading = ref(false);
  let selection = 0;
  let statusRequest = 0;
  const checking = ref(false);
  const error = ref<AppError | null>(null);
  /** i18n key of the last successful action. */
  const notice = ref<string | null>(null);
  /** Selection already loaded, so multiple pages can share one lookup. */
  const loadedFor = ref<string | null>(null);
  // Only one installer emits progress at a time. A job in another game blocks
  // new writes, but must not show installation progress for this selection.
  const running = ref<{ path: string; action: 'install' | 'uninstall' } | null>(null);
  const activity = computed(() => running.value?.path === loadedFor.value ? running.value.action : null);
  const busy = computed(() => loading.value || activity.value !== null);
  const busyElsewhere = computed(() => running.value !== null && !activity.value);
  /** Uninstall asks first: clearing `Mods` cannot be undone. */
  const confirmingUninstall = ref(false);
  const removeMods = ref(false);

  const installed = computed(() => status.value?.installed === true);
  // An unknown version (manual install) is not treated as outdated.
  const outdated = computed(() => installed.value && !!status.value?.version && !!release.value && status.value.version !== release.value.version);

  const downloadStep = computed(() => steps.value.find(job => job.step === 'download') ?? null);
  const downloadedPercent = computed(() => {
    const job = downloadStep.value;
    if (!job?.total) return null;
    return Math.min(100, Math.round((job.downloaded / job.total) * 100));
  });

  let listening: Promise<void> | null = null;
  /** Subscribe once, before work starts, so no early event is missed. */
  function ensureListening(): Promise<void> {
    if (!isTauri()) return Promise.resolve();
    listening ??= listen<unknown>(PROGRESS_EVENT, event => {
      if (!activity.value) return;
      try { steps.value = mergeProgress(steps.value, decodeProgress(event.payload)); }
      catch { /* Ignore payloads this version does not understand. */ }
    }).then(() => undefined).catch(() => { listening = null; });
    return listening;
  }

  function reset() {
    checking.value = false;
    logBusy.value = false;
    status.value = null;
    release.value = null;
    outcome.value = null;
    uninstallReport.value = null;
    steps.value = [];
    log.value = null;
    error.value = null;
    notice.value = null;
    confirmingUninstall.value = false;
    removeMods.value = false;
  }

  async function loadStatus(path: string) {
    const ticket = ++statusRequest;
    loading.value = true;
    try {
      const result = await smapiApi.status(path);
      if (ticket !== statusRequest) return;
      status.value = result;
      const entry = game.installations.find(item => item.path === path);
      if (entry) entry.smapiPath = result.executable;
    } catch (cause) {
      if (ticket === statusRequest) error.value = normalizeError(cause);
    } finally {
      if (ticket === statusRequest) loading.value = false;
    }
  }

  async function refresh(path: string | null) {
    if (path === loadedFor.value && (status.value || loading.value)) return;
    ++selection;
    ++statusRequest;
    loadedFor.value = path;
    reset();
    loading.value = false;
    if (path) await loadStatus(path);
  }

  async function checkRelease() {
    if (checking.value) return;
    const ticket = selection;
    checking.value = true;
    error.value = null;
    try {
      const result = await smapiApi.release();
      if (ticket === selection) release.value = result;
    } catch (cause) {
      if (ticket === selection) error.value = normalizeError(cause);
    } finally {
      if (ticket === selection) checking.value = false;
    }
  }

  async function loadLog() {
    if (logBusy.value) return;
    const ticket = selection;
    logBusy.value = true;
    error.value = null;
    try {
      const result = await smapiApi.log();
      if (ticket === selection) log.value = result;
    } catch (cause) {
      if (ticket === selection) error.value = normalizeError(cause);
    } finally {
      if (ticket === selection) logBusy.value = false;
    }
  }

  function askUninstall() {
    confirmingUninstall.value = true;
  }

  function cancelUninstall() {
    confirmingUninstall.value = false;
    removeMods.value = false;
  }

  async function run(path: string, uninstalling: boolean) {
    if (running.value || loading.value || loadedFor.value !== path) return;
    const ticket = selection;
    const clearMods = removeMods.value;
    // Consume the confirmation once, even if the operation fails.
    if (uninstalling) cancelUninstall();
    running.value = { path, action: uninstalling ? 'uninstall' : 'install' };
    error.value = null;
    notice.value = null;
    steps.value = [];
    try {
      await ensureListening();
      if (ticket !== selection) return;
      let executable: string | null = null;
      if (uninstalling) {
        const result = await smapiApi.uninstall(path, clearMods);
        if (ticket === selection) {
          uninstallReport.value = result;
          outcome.value = null;
          log.value = null;
          notice.value = 'smapi.uninstalledNotice';
        }
      } else {
        const result = await smapiApi.install(path);
        executable = result.executable;
        if (ticket === selection) {
          outcome.value = result;
          uninstallReport.value = null;
          notice.value = 'smapi.installedNotice';
        }
      }
      const entry = game.installations.find(item => item.path === path);
      if (entry) entry.smapiPath = executable;
      await Promise.all([mods.changed(path), path === loadedFor.value ? loadStatus(path) : undefined]);
    } catch (cause) {
      if (ticket === selection) error.value = normalizeError(cause);
    } finally {
      running.value = null;
    }
  }

  function install(path: string) {
    return run(path, false);
  }

  function uninstall(path: string) {
    if (confirmingUninstall.value) return run(path, true);
  }

  return {
    status, release, outcome, uninstallReport, steps, log, logBusy, busy, busyElsewhere, activity, checking, error, notice,
    installed, outdated, downloadStep, downloadedPercent, confirmingUninstall, removeMods,
    refresh, checkRelease, loadLog, askUninstall, cancelUninstall, install, uninstall,
  };
});
