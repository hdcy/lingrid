<script setup lang="ts">
import { ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { openUrl } from '@tauri-apps/plugin-opener';
import AppConfirm from '../../shared/AppConfirm.vue';
import AppIcon from '../../shared/AppIcon.vue';
import AppProgress from '../../shared/AppProgress.vue';
import { useGameStore } from '../game/store';
import { useModsStore } from './store';
import type { InstalledMod } from './types';

const { t, te } = useI18n();
const game = useGameStore();
const mods = useModsStore();
const errorText = (code: string) => t(te(`errors.${code}`) ? `errors.${code}` : 'errors.unexpected');

const onlyUpdates = ref(false);
watch(() => mods.updatable.length, count => { if (!count) onlyUpdates.value = false; });

function refresh() {
  void mods.refresh(game.selectedPath, true);
}

function install() {
  const path = game.selectedPath;
  if (path) void mods.install(path);
}

function toggle(mod: InstalledMod) {
  const path = game.selectedPath;
  if (path) void mods.setEnabled(path, mod, !mod.enabled);
}

function confirmRemove() {
  const target = mods.confirmingRemove;
  if (target && game.selectedPath === target.game) void mods.remove(target.game, target.mod);
}

/** Keep a long dependency list from stretching the card header. */
function dependencyLabel(ids: string[]): string {
  return ids.length <= 2 ? ids.join(', ') : `${ids.slice(0, 2).join(', ')} +${ids.length - 2}`;
}

function openPage(url: string) {
  void openUrl(url).catch(() => { mods.error = { code: 'modPageUnavailable' }; });
}
</script>

<template>
  <section class="page">
    <header class="page-heading">
      <h1>{{ t('mods.title') }}</h1>
      <p class="muted">{{ t('mods.description') }}</p>
    </header>

    <section class="panel" :aria-busy="mods.busy">
      <div class="actions">
        <button class="primary" :disabled="mods.busy || !game.selectedPath" @click="install">
          <AppIcon name="add" />{{ t('mods.install') }}
        </button>
        <button :disabled="mods.busy || !game.selectedPath" @click="refresh">
          <AppIcon name="refresh" />{{ t('mods.refresh') }}
        </button>
        <button :disabled="mods.busy || mods.checking || !game.selectedPath || !mods.mods.length"
          @click="mods.checkUpdates(game.selectedPath)">
          {{ t(mods.checking ? 'mods.checking' : 'mods.check') }}
        </button>
        <button v-if="mods.updatable.length" :aria-pressed="onlyUpdates" @click="onlyUpdates = !onlyUpdates">
          {{ onlyUpdates ? t('mods.showAll') : t('mods.showUpdates', { count: mods.updatable.length }) }}
        </button>
      </div>
      <p v-if="!game.selectedPath" class="muted small">{{ t('mods.noGame') }}</p>
      <p v-else class="muted small">
        {{ t('mods.summary', { enabled: mods.enabled.length, disabled: mods.disabled.length }) }}
      </p>
      <p v-if="mods.updateSummary" class="small" role="status">{{ t('mods.updateSummary', mods.updateSummary) }}</p>
      <AppProgress v-if="mods.checking" :label="t('mods.checking')" />
      <div v-if="mods.updateError" class="notice error" role="alert">
        {{ errorText(mods.updateError.code) }}
        <details v-if="mods.updateError.detail"><summary>{{ t('diagnostics') }}</summary><pre>{{ mods.updateError.detail }}</pre></details>
      </div>
    </section>

    <div v-if="mods.error" class="notice error" role="alert">
      {{ errorText(mods.error.code) }}
      <details v-if="mods.error.detail"><summary>{{ t('diagnostics') }}</summary><pre>{{ mods.error.detail }}</pre></details>
    </div>

    <section v-if="mods.mods.length" aria-live="polite">
      <article v-for="mod in onlyUpdates ? mods.updatable : mods.mods" :key="mod.path" class="panel mod-card">
        <div class="card-heading">
          <h2 :class="{ muted: !mod.enabled }">{{ mod.name }}</h2>
          <span v-if="mod.version" class="badge">{{ mod.version }}</span>
          <span v-if="mod.update?.status === 'available'" class="badge badge-accent">
            {{ t(mod.update.recommended ? 'mods.recommended' : 'mods.newer', { version: mod.update.version }) }}
          </span>
          <span v-else-if="mod.update?.status === 'failed'" class="badge badge-warn">{{ t('mods.checkFailed') }}</span>
          <span v-else-if="mod.update?.status === 'unknown'" class="badge badge-off">{{ t('mods.unknown') }}</span>
          <span v-else-if="mod.update?.status === 'noUpdate'" class="muted small">{{ t('mods.noUpdate') }}</span>
          <span v-if="!mod.enabled" class="badge badge-off">{{ t('mods.disabled') }}</span>
          <span v-if="mod.duplicateId" class="badge badge-warn">{{ t('mods.duplicateId', { id: mod.uniqueId }) }}</span>
          <span v-if="mod.manifestMissing" class="badge">{{ t('mods.noManifest') }}</span>
          <span
            v-if="mod.missingDependencies.length"
            class="badge badge-warn"
            :title="mod.missingDependencies.join(', ')"
          >{{ t('mods.missingDependency', { ids: dependencyLabel(mod.missingDependencies) }) }}</span>
          <span
            v-if="mod.disabledDependencies.length"
            class="badge badge-warn"
            :title="mod.disabledDependencies.join(', ')"
          >{{ t('mods.disabledDependency', { ids: dependencyLabel(mod.disabledDependencies) }) }}</span>
        </div>
        <p v-if="mod.author" class="muted small">{{ t('mods.by', { author: mod.author }) }}</p>
        <p v-if="mod.description" class="small">{{ mod.description }}</p>
        <p class="game-path" dir="ltr">{{ mod.path }}</p>

        <div class="actions">
          <span v-if="mod.disabledByParent" class="muted small">{{ t('mods.parentDisabled') }}</span>
          <button v-else-if="!mod.manifestMissing" :disabled="mods.busy" @click="toggle(mod)">
            {{ t(mod.enabled ? 'mods.disable' : 'mods.enable') }}
          </button>
          <button v-if="mod.update?.status === 'available' && mod.update.url" class="primary"
            @click="openPage(mod.update.url)">{{ t('mods.openUpdate') }}</button>
          <button v-else-if="mod.nexusId" :disabled="mods.busy"
            @click="openPage(`https://www.nexusmods.com/stardewvalley/mods/${mod.nexusId}`)">{{ t('mods.openNexus') }}</button>
          <button class="danger-outline" :disabled="mods.busy" @click="mods.askRemove(game.selectedPath, mod)">
            {{ t('mods.remove') }}
          </button>
        </div>
      </article>
    </section>
    <section v-else-if="game.selectedPath && !mods.busy" class="empty" role="status">
      <h2>{{ t('mods.empty') }}</h2>
      <p class="muted">{{ t('mods.emptyHint') }}</p>
    </section>
    <AppConfirm v-if="mods.confirmingRemove"
      :title="t('mods.removeConfirm', { name: mods.confirmingRemove.mod.name })"
      :description="t('mods.removeWarning')" :confirm-label="t('mods.removeConfirmAction')"
      :cancel-label="t('mods.cancel')" @confirm="confirmRemove" @cancel="mods.cancelRemove()" />
  </section>
</template>
