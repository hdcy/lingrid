<script setup lang="ts">
import { computed, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { useGameStore } from '../game/store';
import { useSmapiStore } from './store';
import type { SmapiJob } from './types';

const { t, te } = useI18n();
const game = useGameStore();
const smapi = useSmapiStore();
const errorText = (code: string) => t(te(`errors.${code}`) ? `errors.${code}` : 'errors.unexpected');

// Local state follows the selected directory; the network is only touched on request.
watch(() => game.selectedPath, path => { void smapi.refresh(path); }, { immediate: true });

const statusText = computed(() => {
  if (!smapi.installed) return t('smapi.notInstalled');
  const version = smapi.status?.version;
  return version ? t('smapi.installed', { version }) : t('smapi.installedUnknown');
});

const installLabel = computed(() => {
  if (smapi.busyElsewhere) return t('smapi.busyElsewhere');
  if (smapi.activity === 'install') return t('smapi.installing');
  if (smapi.outdated && smapi.release) return t('smapi.update', { version: smapi.release.version });
  return t('smapi.install');
});

// Windows keeps the game launcher, so starting through Steam needs a manual step.
const launcherNotice = computed(() =>
  game.selected?.runtime === 'windows' ? 'smapi.launcherKept' : 'smapi.launcherReplaced');

function mib(value: number): string {
  return `${(value / (1024 * 1024)).toFixed(1)} MiB`;
}

function kib(value: number): string {
  return value < 1024 ? `${value} B` : `${(value / 1024).toFixed(1)} KiB`;
}

/** What to show next to a step: live byte counts, a cache note, or how long it took. */
function stepDetail(job: SmapiJob): string {
  if (job.state === 'running') {
    return job.step === 'download' && job.total
      ? t('smapi.steps.downloading', { done: mib(job.downloaded), total: mib(job.total) })
      : t('smapi.steps.running');
  }
  if (job.state === 'failed') return t('smapi.steps.failed');
  if (job.detail === 'cached') return t('smapi.steps.cached');
  return job.elapsedMs >= 100
    ? t('smapi.steps.elapsed', { seconds: (job.elapsedMs / 1000).toFixed(1) })
    : t('smapi.steps.done');
}

const logMeta = computed(() => {
  const log = smapi.log;
  if (!log?.exists) return '';
  const time = log.modifiedMs ? new Date(log.modifiedMs).toLocaleString() : '';
  return t('smapi.log.meta', { time, size: kib(log.size) });
});

function run(action: 'install' | 'confirm' | 'check' | 'ask') {
  if (action === 'check') { void smapi.checkRelease(); return; }
  if (action === 'ask') { smapi.askUninstall(); return; }
  const path = game.selectedPath;
  if (!path) return;
  void (action === 'install' ? smapi.install(path) : smapi.uninstall(path));
}
</script>

<template>
  <section class="panel smapi-panel" :aria-busy="smapi.busy">
    <div class="smapi-heading">
      <h2 class="section-title">{{ t('smapi.title') }}</h2>
      <span class="badge" :class="{ current: smapi.installed }">{{ statusText }}</span>
      <span v-if="smapi.release" class="muted small">{{ t('smapi.latest', { version: smapi.release.version }) }}</span>
    </div>
    <p class="muted small">{{ t('smapi.statusHint') }}</p>
    <div class="actions">
      <button class="primary" :disabled="smapi.busy || smapi.busyElsewhere || !game.selectedPath" @click="run('install')">{{ installLabel }}</button>
      <button :disabled="smapi.busy || smapi.checking || !game.selectedPath" @click="run('check')">
        {{ t(smapi.checking ? 'smapi.checking' : 'smapi.check') }}
      </button>
      <button v-if="smapi.installed && !smapi.confirmingUninstall" :disabled="smapi.busy || smapi.busyElsewhere" @click="run('ask')">
        {{ t('smapi.uninstall') }}
      </button>
    </div>
    <p v-if="!game.selectedPath" class="muted small">{{ t('smapi.noGame') }}</p>

    <div v-if="smapi.confirmingUninstall" class="confirm">
      <p><strong>{{ t('smapi.uninstallConfirm.title') }}</strong></p>
      <p class="muted small">{{ t('smapi.uninstallConfirm.hint') }}</p>
      <label class="checkbox">
        <input v-model="smapi.removeMods" type="checkbox" :disabled="smapi.busy" />
        <span>{{ t('smapi.uninstallConfirm.removeMods') }}</span>
      </label>
      <p v-if="smapi.removeMods" class="warning small">{{ t('smapi.uninstallConfirm.removeModsWarning') }}</p>
      <div class="actions">
        <button class="danger" :disabled="smapi.busy" @click="run('confirm')">
          {{ t(smapi.activity === 'uninstall' ? 'smapi.uninstalling' : 'smapi.uninstallConfirm.confirm') }}
        </button>
        <button :disabled="smapi.busy" @click="smapi.cancelUninstall()">{{ t('smapi.uninstallConfirm.cancel') }}</button>
      </div>
    </div>

    <div v-if="smapi.steps.length" class="job" aria-live="polite">
      <h3 class="job-title">{{ t('smapi.steps.title') }}</h3>
      <ol class="job-steps">
        <li v-for="job in smapi.steps" :key="job.step" :class="job.state">
          <span class="step-dot" aria-hidden="true"></span>
          <span class="step-name">{{ t(`smapi.steps.${job.step}`) }}</span>
          <span class="step-detail muted small">{{ stepDetail(job) }}</span>
        </li>
      </ol>
      <div
        v-if="smapi.downloadedPercent !== null && smapi.downloadStep?.state === 'running'"
        class="progress"
        role="progressbar"
        :aria-label="t('smapi.steps.download')"
        :aria-valuenow="smapi.downloadedPercent"
        aria-valuemin="0"
        aria-valuemax="100"
      >
        <span :style="{ transform: `scaleX(${smapi.downloadedPercent / 100})` }"></span>
      </div>
    </div>

    <div v-if="smapi.notice === 'smapi.installedNotice'" class="notice success" role="status">
      <strong>{{ t('smapi.installedNotice', { version: smapi.outcome?.version }) }}</strong>
      <p class="small">{{ t(launcherNotice) }}</p>
    </div>
    <div v-else-if="smapi.notice === 'smapi.uninstalledNotice'" class="notice success" role="status">
      <strong>{{ t('smapi.uninstalledNotice') }}</strong>
      <p v-if="smapi.uninstallReport" class="small">
        {{ t('smapi.uninstallSummary', { removed: smapi.uninstallReport.removed, mods: smapi.uninstallReport.modsRemoved }) }}
      </p>
    </div>
    <div v-else-if="smapi.notice" class="notice success" role="status">{{ t(smapi.notice) }}</div>
    <div v-if="smapi.error" class="notice error" role="alert">
      {{ errorText(smapi.error.code) }}
      <details v-if="smapi.error.detail"><summary>{{ t('diagnostics') }}</summary><pre>{{ smapi.error.detail }}</pre></details>
    </div>

    <div v-if="game.selectedPath" class="log-panel">
      <div class="log-head">
        <h3 class="job-title">{{ t('smapi.log.title') }}</h3>
        <button :disabled="smapi.logBusy" @click="smapi.loadLog()">
          {{ t(smapi.logBusy ? 'smapi.log.loading' : 'smapi.log.load') }}
        </button>
      </div>
      <p v-if="smapi.log" class="muted small log-path" dir="ltr">{{ smapi.log.path }}</p>
      <p v-if="!smapi.log" class="muted small">{{ t('smapi.log.hint') }}</p>
      <p v-else-if="!smapi.log.exists" class="muted small">{{ t('smapi.log.missing') }}</p>
      <template v-else>
        <p class="muted small">{{ logMeta }}</p>
        <p v-if="smapi.log.truncated" class="muted small">{{ t('smapi.log.truncated') }}</p>
        <pre class="log-body" dir="ltr" tabindex="0">{{ smapi.log.content }}</pre>
      </template>
    </div>
  </section>
</template>

<style scoped>
.smapi-heading { display: flex; flex-wrap: wrap; align-items: center; gap: var(--space-2); margin-bottom: var(--space-4); }
.smapi-heading .section-title { margin: 0; }
.badge.current { background: var(--accent-soft); color: var(--accent-text); }
.job, .log-panel { margin-top: var(--space-4); padding-top: var(--space-4); border-top: 1px solid var(--border); }
.job-title { font: var(--type-caption); letter-spacing: .7px; color: var(--text-muted); margin: 0 0 var(--space-3); }
.job-steps { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: var(--space-2); }
.job-steps li { display: flex; align-items: baseline; gap: var(--space-2); font: var(--type-small); }
.step-dot { width: 8px; height: 8px; border-radius: 50%; background: var(--border-strong); flex-shrink: 0; align-self: center; }
.job-steps li.running .step-dot { background: var(--warning); }
.job-steps li.done .step-dot { background: var(--accent); }
.job-steps li.failed .step-dot { background: var(--danger-text); }
.step-name { flex: 1; min-width: 0; }
.step-detail { flex-shrink: 0; }
.progress { margin-top: var(--space-3); height: 6px; border-radius: var(--shape-full); background: var(--bg-subtle); overflow: hidden; }
.progress span { display: block; height: 100%; background: var(--accent); transform-origin: left; transition: transform var(--duration-medium) var(--ease-standard); }
.checkbox { display: flex; align-items: center; gap: var(--space-2); font: var(--type-small); margin-block: var(--space-3); }
.checkbox input { width: 16px; height: 16px; }
.log-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: var(--space-2); }
.log-path { font: var(--type-code); overflow-wrap: anywhere; }
.log-body { max-height: 320px; overflow: auto; background: var(--bg-subtle); border: 1px solid var(--border); border-radius: var(--shape-medium); padding: var(--space-3); margin: 0; }
</style>
