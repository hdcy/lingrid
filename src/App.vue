<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch, watchEffect } from 'vue';
import { useRoute } from 'vue-router';
import { useI18n } from 'vue-i18n';
import { navigation } from './app/navigation';
import { useGameStore } from './features/game/store';
import { useModsStore } from './features/mods/store';
import { useNexusStore } from './features/nexus/store';
import { preferenceError } from './shared/preferences';
import { ripple } from './shared/ripple';
import AppIcon from './shared/AppIcon.vue';
import AppSnackbar from './shared/AppSnackbar.vue';

const { t } = useI18n();
const route = useRoute();
const game = useGameStore();
const mods = useModsStore();
const nexus = useNexusStore();
const content = ref<HTMLElement | null>(null);
const snackbar = ref<string | null>(null);
function showNotice(key: string | null, previous: string | null) {
  // Installation reports with folder names stay on the Nexus page.
  if (key && key !== 'nexus.installedNotice') snackbar.value = key;
  else if (previous === snackbar.value) snackbar.value = null;
}
watch(() => mods.notice, showNotice);
watch(() => nexus.notice, showNotice);

const pageTitle = computed(() => t(navigation.find(item => item.name === route.name)?.label ?? 'title'));
const status = computed(() => game.busy ? 'scanning' : game.error || game.selectionNotice ? 'shell.attention' : game.selected ? 'shell.selected' : 'shell.noSelection');

onMounted(() => { void game.scan(); });
watch(() => game.selectedPath, path => { void mods.selectGame(path); }, { immediate: true });
// The store queues links until a game is selected and the current job finishes.
void nexus.ensureListening();
watchEffect(() => { document.title = `${pageTitle.value} · Lingrid`; });
watch(() => route.path, async () => {
  await nextTick();
  if (content.value) {
    content.value.scrollTop = 0;
    content.value.focus({ preventScroll: true });
  }
});
</script>

<template>
  <div class="desktop-shell" @pointerdown="ripple" @keydown="ripple">
    <a class="skip-link" href="#page-content">{{ t('shell.skip') }}</a>
    <aside class="sidebar">
      <div class="brand" title="Lingrid">
        <span class="brand-mark"><AppIcon name="leaf" /></span>
        <div class="brand-copy"><strong>Lingrid</strong><span>Stardew Valley</span></div>
      </div>
      <p class="nav-caption">{{ t('nav.workspace') }}</p>
      <nav :aria-label="t('nav.label')" class="navigation">
        <RouterLink v-for="item in navigation" :key="item.name" :to="item.path" class="nav-item" :class="{ 'nav-bottom': item.bottom }" :title="t(item.label)">
          <AppIcon :name="item.icon" /><span class="nav-label">{{ t(item.label) }}</span>
          <span v-if="item.name === 'mods' && mods.updatable.length" class="update-count"
            :title="t('mods.availableCount', { count: mods.updatable.length })">{{ mods.updatable.length }}</span>
        </RouterLink>
      </nav>
      <div class="sidebar-game" :title="game.selected?.path ?? t('shell.noSelection')">
        <span class="status-dot" :class="{ connected: !!game.selected }"></span>
        <div class="sidebar-game-copy"><span>{{ t('shell.currentGame') }}</span><strong>Stardew Valley</strong></div>
      </div>
    </aside>

    <div class="workspace">
      <header class="workspace-header">
        <div class="breadcrumb"><span>Lingrid</span><span aria-hidden="true">/</span><strong>{{ pageTitle }}</strong></div>
        <span class="workspace-context">Stardew Valley</span>
      </header>
      <main id="page-content" ref="content" class="page-content" tabindex="-1" :aria-label="pageTitle">
        <div v-if="preferenceError" class="notice" role="alert">{{ t('storageError') }}</div>
        <RouterView v-slot="{ Component }">
          <KeepAlive :max="5"><component :is="Component" /></KeepAlive>
        </RouterView>
      </main>
      <footer class="statusbar">
        <span class="statusbar-state" role="status"><span class="status-dot" :class="{ connected: !!game.selected && !game.error && !game.selectionNotice, busy: game.busy }"></span>{{ t(status) }}</span>
        <span class="statusbar-label">{{ t('shell.local') }}</span>
      </footer>
      <AppSnackbar :message="snackbar && t(snackbar)" @dismiss="snackbar = null" />
    </div>
  </div>
</template>

<style scoped>
.desktop-shell { display: grid; grid-template-columns: 216px minmax(0, 1fr); height: 100vh; height: 100dvh; overflow: hidden; }
.sidebar { min-height: 0; display: flex; flex-direction: column; background: var(--bg-sidebar); padding: var(--space-6) var(--space-3) var(--space-4); }
.brand { display: flex; align-items: center; gap: var(--space-3); padding-inline: var(--space-3); margin-bottom: var(--space-8); }
.brand-mark { display: grid; place-items: center; width: 40px; height: 40px; flex-shrink: 0; color: var(--accent-contrast); background: var(--accent); border-radius: var(--shape-large); }
.brand-mark svg { width: 24px; height: 24px; }
.brand-copy { display: flex; flex-direction: column; }
.brand-copy strong { font: var(--type-title-large); letter-spacing: -.5px; }
.brand-copy span { font: var(--type-caption); color: var(--text-muted); }
.nav-caption { padding-inline: var(--space-4); font: var(--type-caption); color: var(--text-muted); margin: 0 0 var(--space-2); letter-spacing: .7px; }
.navigation { display: flex; flex-direction: column; gap: var(--space-1); flex: 1; min-height: 0; overflow-y: auto; }
.nav-item { display: flex; align-items: center; gap: var(--space-3); min-height: 48px; flex-shrink: 0; padding: var(--space-3) var(--space-4); border-radius: var(--shape-full); text-decoration: none; font: var(--type-label); color: var(--text-muted); }
.nav-item svg { width: 20px; height: 20px; flex-shrink: 0; }
.nav-item:focus-visible { outline-offset: -3px; }
.nav-item:hover { background: var(--bg-hover); color: var(--accent-text); }
.nav-item.router-link-exact-active { color: var(--accent-text); background: var(--accent-soft); font-weight: 650; }
.nav-bottom { margin-top: auto; }
.update-count { margin-inline-start: auto; padding: 2px var(--space-2); font: var(--type-caption); border-radius: var(--shape-full); background: var(--accent); color: var(--accent-contrast); }
.sidebar-game { display: flex; align-items: center; gap: var(--space-3); margin-top: var(--space-4); padding: var(--space-4) var(--space-4) 0; border-top: 1px solid var(--border); }
.sidebar-game-copy { display: flex; flex-direction: column; min-width: 0; }
.sidebar-game-copy span { font: var(--type-caption); color: var(--text-muted); }
.sidebar-game-copy strong { font: var(--type-label); }
.workspace { display: flex; flex-direction: column; min-width: 0; min-height: 0; background: var(--bg-app); }
.workspace-header { display: flex; align-items: center; justify-content: space-between; gap: var(--space-4); min-height: 56px; flex-shrink: 0; padding: var(--space-3) var(--space-6); background: var(--bg-header); font: var(--type-small); }
.breadcrumb { display: flex; align-items: center; gap: var(--space-3); color: var(--text-muted); }
.breadcrumb strong { color: var(--text); font-weight: 500; }
.workspace-context { color: var(--text-muted); font: var(--type-caption); }
.page-content { flex: 1; overflow: auto; min-height: 0; padding: var(--space-3) var(--space-6) var(--space-6); scrollbar-gutter: stable; }
.page-content:focus { outline: none; }
.statusbar { display: flex; align-items: center; justify-content: space-between; gap: var(--space-4); padding: var(--space-2) var(--space-6); font: var(--type-caption); color: var(--text-muted); flex-shrink: 0; background: var(--bg-statusbar); }
.statusbar-state { display: flex; align-items: center; gap: var(--space-2); }
.status-dot { width: 6px; height: 6px; border-radius: 50%; background: var(--border-strong); }
.status-dot.connected { background: var(--accent); }
.status-dot.busy { background: var(--warning); }
.skip-link { position: fixed; inset-block-start: -100px; inset-inline-start: 10px; z-index: 10; padding: var(--space-2) var(--space-4); background: var(--bg-panel); color: var(--text); }
.skip-link:focus { inset-block-start: 10px; }
@media (max-width: 760px) {
  .desktop-shell { grid-template-columns: 68px minmax(0, 1fr); }
  .sidebar { padding-inline: var(--space-2); }
  .brand { justify-content: center; padding-inline: 0; }
  .brand-copy, .nav-caption, .sidebar-game-copy { display: none; }
  .nav-label { position: absolute; width: 1px; height: 1px; padding: 0; overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; }
  .nav-item { position: relative; justify-content: center; padding-inline: 0; }
  .update-count { position: absolute; top: 0; inset-inline-end: 0; padding: 0 var(--space-1); font-size: 10px; }
  .sidebar-game { justify-content: center; padding-inline: 0; }
  .page-content { padding: var(--space-3) var(--space-4); }
  .workspace-header { padding-inline: var(--space-4); }
}
@media (max-width: 460px) {
  .page-content { padding: var(--space-3); }
  .workspace-context, .statusbar-label { display: none; }
}
</style>

<style src="./styles.css"></style>
