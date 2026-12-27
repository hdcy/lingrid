<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, watchEffect } from 'vue';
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
const nav = ref<HTMLElement | null>(null);
const offsets = new Map<string, number>();
const backwards = ref(false);
const position = (path: string) => navigation.findIndex(item => item.path === path);

// On WebKitGTK the scrolling thread can run slower than the compositor. Keep
// the real scroll position (including the scrollbar), and animate just the
// distance between the previous visible position and the new native one.
let glide: { port: HTMLElement; layer: HTMLElement; animation: Animation; target: number } | undefined;

function stopGlide() {
  if (!glide) return;
  glide.animation.cancel();
  glide.port.classList.remove('gliding');
  glide = undefined;
}

// WebKit can present a more recent transform than the document timeline.
function visibleOffset(layer: HTMLElement) {
  const transform = getComputedStyle(layer).transform;
  return transform === 'none' ? 0 : new DOMMatrixReadOnly(transform).m42;
}

// A press during a glide must keep the item under the pointer in place.
function interruptGlide() {
  if (!glide) return;
  const { port, layer, target } = glide;
  if (Math.abs(port.scrollTop - target) < 1) {
    port.scrollTop = Math.round(port.scrollTop - visibleOffset(layer));
  }
  stopGlide();
}

function glideBy(event: WheelEvent | KeyboardEvent, delta: number, unit = 0) {
  if (event.defaultPrevented || !event.cancelable || event.ctrlKey || event.metaKey || event.altKey
      || document.documentElement.hasAttribute('data-reduced-motion') || !(event.target instanceof Element)) return;
  let port = event.target === document.body ? content.value : event.target.closest<HTMLElement>('[data-scroll]');
  while (port) {
    const top = port.scrollTop;
    const limit = port.scrollHeight - port.clientHeight;
    const previous = glide?.port === port && Math.abs(glide.target - top) < 1 ? glide : undefined;
    const start = previous?.target ?? top;
    const pixels = delta * (unit === 1 ? 22 : unit === 2 ? port.clientHeight : 1);
    const target = Math.max(0, Math.min(limit, start + pixels));
    if (target === start) {
      // Let the page take over at the edge of the log, but never behind a modal.
      if (port.matches('dialog')) return;
      port = port.parentElement?.closest<HTMLElement>('[data-scroll]') ?? null;
      continue;
    }
    const layer = port.querySelector<HTMLElement>(':scope > .scroll-track > .scroll-layer');
    if (!layer) return;
    event.preventDefault();
    const distance = Math.round(target) - top + (previous ? visibleOffset(layer) : 0);
    const frames = [
      { transform: `translate3d(0,${distance}px,0)` },
      { transform: 'translate3d(0,0,0)' },
    ];
    port.scrollTop = Math.round(target);
    let animation: Animation;
    if (previous?.layer === layer && previous.animation.playState === 'running'
        && previous.animation.effect instanceof KeyframeEffect) {
      animation = previous.animation;
      previous.animation.effect.setKeyframes(frames);
    } else {
      stopGlide();
      port.classList.add('gliding');
      animation = layer.animate(frames, { duration: 120, easing: 'cubic-bezier(.33,.66,.67,1)' });
      animation.onfinish = animation.oncancel = () => {
        if (glide?.animation === animation && animation.playState !== 'running') stopGlide();
      };
    }
    animation.startTime = document.timeline.currentTime;
    glide = { port, layer, animation, target };
    return;
  }
}

function scrollWheel(event: WheelEvent) {
  if (event.shiftKey || !event.deltaY || Math.abs(event.deltaX) > Math.abs(event.deltaY)
      || !(event.target instanceof Element) || event.target.closest('select, textarea, input[type=number]')) return;
  glideBy(event, event.deltaY, event.deltaMode);
}

function scrollKey(event: KeyboardEvent) {
  if (!(event.target instanceof Element) || event.target.closest('input, textarea, select, [contenteditable]')) return;
  if (event.key === ' ' && !event.target.closest('button, summary, a')) {
    glideBy(event, event.shiftKey ? -.9 : .9, 2);
  } else if (!event.shiftKey && (event.key === 'PageDown' || event.key === 'PageUp')) {
    glideBy(event, event.key === 'PageDown' ? .9 : -.9, 2);
  } else if (!event.shiftKey && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
    glideBy(event, event.key === 'ArrowDown' ? 40 : -40);
  } else if (['Tab', 'Home', 'End'].includes(event.key)) {
    stopGlide();
  }
}

function alignIndicator() {
  const current = nav.value?.querySelector<HTMLElement>('[aria-current="page"]');
  if (current) nav.value?.style.setProperty('--selected-y', current.offsetTop + 'px');
}

function moveFocus(event: KeyboardEvent) {
  if (event.altKey || event.ctrlKey || event.metaKey || !nav.value) return;
  const links = [...nav.value.querySelectorAll('a')];
  const index = links.indexOf(event.target as HTMLAnchorElement);
  const next = { ArrowUp: index - 1, ArrowDown: index + 1, Home: 0, End: links.length - 1 };
  if (index < 0 || !(event.key in next)) return;
  event.preventDefault();
  links[(next[event.key as keyof typeof next] + links.length) % links.length]?.focus();
}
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

const resize = new ResizeObserver(alignIndicator);
const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
onMounted(() => {
  if (/Linux/.test(navigator.platform) && /AppleWebKit/.test(navigator.userAgent)
      && !/Chrome|Android/.test(navigator.userAgent) && CSS.supports('overflow', 'clip')) {
    document.addEventListener('wheel', scrollWheel, { passive: false });
    document.addEventListener('keydown', scrollKey);
    document.addEventListener('pointerdown', interruptGlide, true);
    reducedMotion.addEventListener('change', stopGlide);
  }
  if (nav.value) resize.observe(nav.value);
  void game.scan();
});
onBeforeUnmount(() => {
  resize.disconnect();
  document.removeEventListener('wheel', scrollWheel);
  document.removeEventListener('keydown', scrollKey);
  document.removeEventListener('pointerdown', interruptGlide, true);
  reducedMotion.removeEventListener('change', stopGlide);
  stopGlide();
});
watch(() => game.selectedPath, path => { void mods.selectGame(path); }, { immediate: true });
// The store queues links until a game is selected and the current job finishes.
void nexus.ensureListening();
watchEffect(() => { document.title = `${pageTitle.value} · Lingrid`; });
watch(() => route.path, async (path, from) => {
  stopGlide();
  if (content.value) offsets.set(from, content.value.scrollTop);
  backwards.value = position(path) < position(from);
  await nextTick();
  if (path !== route.path) return;
  alignIndicator();
  if (content.value) {
    content.value.scrollTop = offsets.get(path) ?? 0;
    content.value.focus({ preventScroll: true });
  }
});
</script>

<template>
  <div class="desktop-shell" @pointerdown="ripple" @keydown="ripple">
    <a class="skip-link" href="#page-content">{{ t('shell.skip') }}</a>
    <aside class="sidebar">
      <div class="brand" title="Lingrid">
        <span class="brand-mark" :class="{ scanning: game.busy }"><AppIcon name="leaf" /></span>
        <div class="brand-copy"><strong>Lingrid</strong><span>Stardew Valley</span></div>
      </div>
      <p class="nav-caption">{{ t('nav.workspace') }}</p>
      <nav ref="nav" :aria-label="t('nav.label')" class="navigation" data-scroll @keydown="moveFocus">
        <div class="scroll-track"><div class="scroll-layer">
          <span class="nav-indicator" aria-hidden="true"></span>
          <RouterLink v-for="item in navigation" :key="item.name" :to="item.path" class="nav-item" :class="{ 'nav-bottom': item.bottom }" :title="t(item.label)">
            <AppIcon :name="item.icon" /><span class="nav-label">{{ t(item.label) }}</span>
            <span v-if="item.name === 'mods' && mods.updatable.length" :key="mods.updatable.length" class="update-count"
              :title="t('mods.availableCount', { count: mods.updatable.length })">{{ mods.updatable.length }}</span>
          </RouterLink>
        </div></div>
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
      <main id="page-content" ref="content" class="page-content" data-scroll :class="{ backwards }" tabindex="-1" :aria-label="pageTitle">
        <div class="scroll-track"><div class="scroll-layer">
          <div v-if="preferenceError" class="notice" role="alert">{{ t('storageError') }}</div>
          <RouterView v-slot="{ Component }">
            <KeepAlive :max="5"><component :is="Component" /></KeepAlive>
          </RouterView>
        </div></div>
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
.brand-mark { display: grid; place-items: center; width: 40px; height: 40px; flex-shrink: 0; color: var(--accent-contrast); background: var(--accent); border-radius: 31.5%; }
.brand-mark svg { width: 88%; height: 88%; stroke-width: 1.83; transition: transform var(--duration-medium) var(--ease-spatial); }
.brand:hover .brand-mark svg, .brand-mark.scanning svg { transform: rotate(-18deg) scale(1.16); }
.brand-copy { display: flex; flex-direction: column; }
.brand-copy strong { font: var(--type-title-large); letter-spacing: -.5px; }
.brand-copy span { font: var(--type-caption); color: var(--text-muted); }
.nav-caption { padding-inline: var(--space-4); font: var(--type-caption); color: var(--text-muted); margin: 0 0 var(--space-2); letter-spacing: .7px; }
.navigation { flex: 1; min-height: 0; overflow-y: auto; }
.navigation .scroll-track { display: grid; min-height: 100%; }
.navigation .scroll-layer { position: relative; display: flex; flex-direction: column; gap: var(--space-1); }
.nav-indicator {
  position: absolute;
  inset: 0 0 auto;
  height: 48px;
  border-radius: var(--shape-full);
  background: var(--accent-soft);
  transform: translateY(var(--selected-y, -100%));
  transition: transform var(--duration-page) var(--ease-standard);
  pointer-events: none;
}
.nav-item { position: relative; overflow: hidden; display: flex; align-items: center; gap: var(--space-3); height: 48px; flex-shrink: 0; padding: var(--space-3) var(--space-4); border-radius: var(--shape-full); text-decoration: none; font: var(--type-label); color: var(--text-muted); }
.nav-item svg { width: 20px; height: 20px; flex-shrink: 0; transition: transform var(--duration-medium) var(--ease-spatial); }
.nav-item:focus-visible { outline-offset: -3px; }
.nav-item:hover { background: var(--bg-hover); color: var(--accent-text); }
.nav-item.router-link-exact-active { color: var(--accent-text); background: transparent; font-weight: 650; }
.nav-item.router-link-exact-active svg { transform: scale(1.14); }
.nav-bottom { margin-top: auto; }
.update-count { margin-inline-start: auto; padding: 2px var(--space-2); font: var(--type-caption); border-radius: var(--shape-full); background: var(--accent); color: var(--accent-contrast); animation: count-in var(--duration-medium) var(--ease-spatial); }
@keyframes count-in { from { transform: scale(.6); opacity: 0; } }
.sidebar-game { display: flex; align-items: center; gap: var(--space-3); margin-top: var(--space-4); padding: var(--space-4) var(--space-4) 0; border-top: 1px solid var(--border); }
.sidebar-game-copy { display: flex; flex-direction: column; min-width: 0; }
.sidebar-game-copy span { font: var(--type-caption); color: var(--text-muted); }
.sidebar-game-copy strong { font: var(--type-label); }
.workspace { display: flex; flex-direction: column; min-width: 0; min-height: 0; background: var(--bg-app); }
.workspace-header { display: flex; align-items: center; justify-content: space-between; gap: var(--space-4); min-height: 56px; flex-shrink: 0; padding: var(--space-3) var(--space-6); background: var(--bg-header); font: var(--type-small); }
.breadcrumb { display: flex; align-items: center; gap: var(--space-3); color: var(--text-muted); }
.breadcrumb strong { color: var(--text); font-weight: 500; }
.workspace-context { color: var(--text-muted); font: var(--type-caption); }
/* The router restores scrollTop. Don't anchor to the page as it slides into place. */
.page-content { flex: 1; overflow: auto; overflow-anchor: none; min-height: 0; padding: var(--space-3) var(--space-6) var(--space-6); scrollbar-gutter: stable; }
.page-content:focus { outline: none; }
.backwards { --page-shift: -16px; }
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
  .nav-item { justify-content: center; padding-inline: 0; }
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
