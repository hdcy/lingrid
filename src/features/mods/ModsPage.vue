<script setup lang="ts">
import { ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { openExternal } from '../../shared/ipc';
import AppConfirm from '../../shared/AppConfirm.vue';
import AppIcon from '../../shared/AppIcon.vue';
import AppProgress from '../../shared/AppProgress.vue';
import { useGameStore } from '../game/store';
import { useModsStore, type ModRow } from './store';

const { t, te, locale } = useI18n();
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

function toggle(event: Event, mod: ModRow) {
  // Keep the thumb at its confirmed position until the filesystem scan returns.
  (event.currentTarget as HTMLInputElement).checked = mod.enabled;
  if (game.selectedPath) void mods.setEnabled(game.selectedPath, mod, !mod.enabled);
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
  void openExternal(url).catch(() => { mods.error = { code: 'modPageUnavailable' }; });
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
          <AppIcon :name="mods.installing ? 'mods' : 'add'" />{{ t(mods.installing ? 'mods.installing' : 'mods.install') }}
        </button>
        <button :disabled="mods.busy || !game.selectedPath" @click="refresh">
          <AppIcon name="refresh" />{{ t('mods.refresh') }}
        </button>
        <button class="check-button" :class="{ checking: mods.checking }"
          :disabled="mods.busy || mods.checking || !game.selectedPath || !mods.mods.length"
          @click="mods.checkUpdates(game.selectedPath)">
          <AppIcon name="search" />
          {{ t(mods.checking ? 'mods.checking' : 'mods.check') }}
        </button>
        <button v-if="mods.updatable.length" :aria-pressed="onlyUpdates" @click="onlyUpdates = !onlyUpdates">
          {{ onlyUpdates ? t('mods.showAll') : t('mods.showUpdates', { count: mods.updatable.length }) }}
        </button>
      </div>
      <p v-if="!game.selectedPath" class="muted small">{{ t('mods.noGame') }} <RouterLink to="/game">{{ t('overview.manage') }}</RouterLink></p>
      <p v-else class="muted small">
        {{ t('mods.summary', { enabled: mods.enabled.length, disabled: mods.disabled.length }) }}
      </p>
      <p v-if="mods.updateSummary && !mods.checking" class="small results" role="status">{{ t('mods.updateSummary', mods.updateSummary) }}</p>
      <AppProgress v-if="mods.checking || mods.installing" :label="t(mods.installing ? 'mods.installing' : 'mods.checking')" />
      <div v-if="mods.installedFolders.length" class="notice success results" role="status">
        <strong>{{ t('mods.installCount', { count: mods.installedFolders.length }) }}</strong>
        <div class="badges">
          <span v-for="folder in mods.installedFolders" :key="folder" class="badge" dir="ltr">{{ folder }}</span>
        </div>
      </div>
      <div v-if="mods.updateError" class="notice error" role="alert">
        {{ errorText(mods.updateError.code) }}
        <details v-if="mods.updateError.detail"><summary>{{ t('diagnostics') }}</summary><pre>{{ mods.updateError.detail }}</pre></details>
      </div>
    </section>

    <div v-if="mods.error" class="notice error" role="alert">
      {{ errorText(mods.error.code) }}
      <details v-if="mods.error.detail"><summary>{{ t('diagnostics') }}</summary><pre>{{ mods.error.detail }}</pre></details>
    </div>

    <fieldset v-if="mods.mods.length" class="mod-list" :disabled="mods.busy" :aria-label="t('mods.title')">
      <TransitionGroup name="card" :css="mods.mods.length <= 100">
        <article v-for="mod in onlyUpdates ? mods.updatable : mods.mods" :key="mod.rowId"
          v-memo="[mod, mod.update, locale]" class="panel mod-card" :class="{ off: !mod.enabled }">
          <div class="mod-header">
            <span class="mod-mark"><AppIcon name="mods" /></span>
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
            </div>
            <input v-if="!mod.disabledByParent && !mod.manifestMissing" type="checkbox" role="switch"
              :checked="mod.enabled" :aria-label="mod.name" :title="t(mod.enabled ? 'mods.disable' : 'mods.enable')"
              @change="toggle($event, mod)" />
          </div>
          <div v-if="mod.missingDependencies.length || mod.disabledDependencies.length" class="badges dependency" role="status">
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
          <p v-if="mod.disabledByParent" class="muted small">{{ t('mods.parentDisabled') }}</p>
          <div class="card-footer">
            <span class="game-path muted" dir="ltr">{{ mod.path }}</span>
            <button v-if="mod.update?.status === 'available' && mod.update.url" class="primary"
              @click="openPage(mod.update.url)">{{ t('mods.openUpdate') }}</button>
            <button v-else-if="mod.nexusId"
              @click="openPage(`https://www.nexusmods.com/stardewvalley/mods/${mod.nexusId}`)">{{ t('mods.openNexus') }}</button>
            <button class="danger-outline" @click="mods.askRemove(game.selectedPath, mod)">
              {{ t('mods.remove') }}
            </button>
          </div>
        </article>
      </TransitionGroup>
    </fieldset>
    <section v-else-if="game.selectedPath && !mods.busy && !mods.error" class="empty" role="status">
      <AppIcon name="mods" />
      <h2>{{ t('mods.empty') }}</h2>
      <p class="muted">{{ t('mods.emptyHint') }}</p>
    </section>
    <AppConfirm v-if="mods.confirmingRemove"
      :title="t('mods.removeConfirm', { name: mods.confirmingRemove.mod.name })"
      :description="t('mods.removeWarning')" :confirm-label="t('mods.removeConfirmAction')"
      :cancel-label="t('mods.cancel')" @confirm="confirmRemove" @cancel="mods.cancelRemove()" />
  </section>
</template>

<style scoped>
.mod-list { min-width: 0; padding: 0; margin: 0; border: 0; }
.mod-card {
  content-visibility: auto;
  contain-intrinsic-block-size: auto 144px;
  padding-block: var(--space-4);
  overflow-wrap: anywhere;
}
.mod-header, .card-footer { display: flex; align-items: center; gap: var(--space-3); }
.mod-mark {
  display: grid;
  flex: none;
  width: 40px;
  height: 40px;
  place-items: center;
  background: var(--accent-soft);
  color: var(--accent-text);
  border-radius: 15px;
  transform: rotate(-6deg);
  transition: transform var(--duration-medium) var(--ease-spatial);
}
.mod-mark svg { width: 24px; height: 24px; }
.off .mod-mark { transform: rotate(0) scale(.9); background: var(--bg-subtle); color: var(--text-muted); }
.card-heading { flex: 1; min-width: 0; }
.card-footer { flex-wrap: wrap; gap: var(--space-2); margin-top: var(--space-3); }
.card-footer .game-path { flex: 1 1 200px; margin: 0; }
.results, .dependency { animation: appear var(--duration-page) var(--ease-standard); }
.dependency, .results .badges { margin-top: var(--space-3); }
.check-button.checking { background: var(--accent-soft); border-color: transparent; color: var(--accent-text); opacity: 1; }
.check-button.checking svg { animation: appear var(--duration-page) var(--ease-spatial); }
.card-move { transition: transform var(--duration-page) var(--ease-standard); }
.card-enter-active { animation: appear var(--duration-page) var(--ease-spatial); }
@keyframes appear { from { opacity: 0; transform: translateY(10px) scale(.98); } }
</style>
