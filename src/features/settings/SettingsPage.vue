<script setup lang="ts">
import { onBeforeUnmount, onDeactivated, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { languages, setLocale } from '../../i18n';
import AppField from '../../shared/AppField.vue';
import AppIcon from '../../shared/AppIcon.vue';
import AppMotif from '../../shared/AppMotif.vue';
import AppProgress from '../../shared/AppProgress.vue';
import { resolvedMode, setThemeAccent, setThemeMode, themeAccent, themeAccents, themeMode, themeModes, type ThemeMode } from '../../shared/theme';
import { useNexusStore } from '../nexus/store';
import { useModsStore } from '../mods/store';

const { t, te, locale } = useI18n();
const nexus = useNexusStore();
const mods = useModsStore();
const apiKey = ref('');
const errorText = (code: string) => t(te(`errors.${code}`) ? `errors.${code}` : 'errors.unexpected');

// Show whether a key is already stored; the key itself never comes back from the backend.
void nexus.loadKeyStatus();

function saveKey() {
  void nexus.saveKey(apiKey.value).then(() => { apiKey.value = ''; });
}

// Scale a fixed circular mask on the compositor. The shell must stay at 1:1
// throughout. Sample its reciprocal scale at geometric intervals and match
// both endpoint slopes to avoid visible drift between keyframes.
function counterScale(radius: number): Keyframe[] {
  const count = Math.ceil(Math.log(radius) / Math.log(1.08));
  const ratio = radius ** (1 / count);
  const easing = `cubic-bezier(.333333,${ratio / 3},.666667,${1 - 1 / (3 * ratio)})`;
  return Array.from({ length: count + 1 }, (_, i) => {
    const size = radius ** (i / count);
    return { offset: (size - 1) / (radius - 1), transform: `scale(${radius / size})`, easing };
  });
}

let reveal: { mask: Animation; surface: Animation; finish: () => void } | undefined;
const endReveal = () => reveal?.finish();
onDeactivated(endReveal);
onBeforeUnmount(endReveal);
watch([themeAccent, locale], endReveal);

function chooseMode(mode: ThemeMode, event: MouseEvent) {
  if (mode === themeMode.value) return;
  const previous = resolvedMode.value;
  setThemeMode(mode);
  if (resolvedMode.value === previous) return;
  if (document.documentElement.hasAttribute('data-reduced-motion')) return endReveal();
  if (reveal?.mask.playState === 'running') {
    // Reversing at time zero would start at the far end of the animation.
    if (!reveal.mask.currentTime) return endReveal();
    reveal.mask.reverse();
    reveal.surface.reverse();
    return;
  }
  endReveal();
  const button = event.currentTarget as HTMLElement;
  const shell = button.closest<HTMLElement>('.desktop-shell');
  const app = shell?.parentElement;
  if (!shell || !app || !CSS.supports('mask-image', 'radial-gradient(black, transparent)')) return;

  // Keep an inert copy of the old palette behind the live, clickable window.
  const box = button.getBoundingClientRect();
  const x = box.left + box.width / 2;
  const y = box.top + box.height / 2;
  const radius = Math.ceil(Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y))) + 2;
  const layer = shell.cloneNode(true) as HTMLElement;
  layer.inert = true;
  layer.setAttribute('aria-hidden', 'true');
  layer.classList.add('theme-snapshot');
  layer.dataset.theme = previous;
  layer.dataset.accent = themeAccent.value;
  layer.querySelectorAll('[id]').forEach(node => node.removeAttribute('id'));
  layer.querySelectorAll('.ripple').forEach(node => node.remove());
  layer.querySelectorAll<HTMLInputElement>('input[type=password]').forEach(input => { input.value = ''; });
  const language = layer.querySelector('select');
  if (language) language.value = locale.value;
  document.body.append(layer);
  for (const selector of ['.page-content', '.navigation']) {
    const copy = layer.querySelector(selector);
    if (copy) copy.scrollTop = shell.querySelector(selector)?.scrollTop ?? 0;
  }

  // Pin the two colours until both animations finish, including during reversal.
  app.dataset.theme = resolvedMode.value;
  app.dataset.accent = themeAccent.value;
  app.style.setProperty('--reveal-x', `${x}px`);
  app.style.setProperty('--reveal-y', `${y}px`);
  app.style.setProperty('--reach', `${radius}px`);
  app.classList.add('theme-reveal');
  const timing = { duration: 820, easing: 'cubic-bezier(.35,.08,.42,1)', fill: 'both' as const };
  const mask = app.animate([{ transform: `scale(${1 / radius})` }, { transform: 'scale(1)' }], timing);
  const surface = shell.animate(counterScale(radius), timing);
  const finish = () => {
    if (reveal?.mask !== mask) return;
    reveal = undefined;
    mask.cancel();
    surface.cancel();
    app.classList.remove('theme-reveal');
    delete app.dataset.theme;
    delete app.dataset.accent;
    for (const key of ['--reveal-x', '--reveal-y', '--reach']) app.style.removeProperty(key);
    layer.remove();
    window.removeEventListener('resize', finish);
    shell.removeEventListener('scroll', finish, true);
    motion.removeEventListener('change', finish);
  };
  const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
  reveal = { mask, surface, finish };
  motion.addEventListener('change', finish);
  window.addEventListener('resize', finish);
  shell.addEventListener('scroll', finish, true);
  mask.onfinish = mask.oncancel = surface.oncancel = finish;
}
</script>

<template>
  <section class="page">
    <header class="page-heading">
      <h1>{{ t('nav.settings') }}</h1>
      <p class="muted">{{ t('settings.description') }}</p>
    </header>
    <section class="panel settings-panel">
      <h2 class="section-title">{{ t('settings.appearance') }}</h2>
      <div class="setting-row">
        <div><label for="language">{{ t('language') }}</label><p id="language-hint" class="muted small">{{ t('settings.languageHint') }}</p></div>
        <select id="language" :value="locale" aria-describedby="language-hint" @change="setLocale(($event.target as HTMLSelectElement).value)">
          <option v-for="language in languages" :key="language.locale" :value="language.locale">{{ language.nativeName }}</option>
        </select>
      </div>
      <div class="setting-row">
        <div><span class="setting-label">{{ t('settings.themeMode') }}</span><p class="muted small">{{ t('settings.themeModeHint') }}</p></div>
        <div class="choices" role="group" :aria-label="t('settings.themeMode')" :style="{ '--mode': themeModes.indexOf(themeMode) }">
          <button
            v-for="mode in themeModes"
            :key="mode"
            type="button"
            :aria-pressed="themeMode === mode"
            @click="chooseMode(mode, $event)"
          ><AppIcon :name="mode" />{{ t(`settings.modes.${mode}`) }}</button>
        </div>
      </div>
      <div class="setting-row">
        <div><span class="setting-label">{{ t('settings.accent') }}</span><p class="muted small">{{ t('settings.accentHint') }}</p></div>
        <div class="swatches" role="group" :aria-label="t('settings.accent')">
          <button
            v-for="accent in themeAccents"
            :key="accent"
            type="button"
            class="swatch"
            :class="[`swatch-${accent}`, { active: themeAccent === accent }]"
            :aria-pressed="themeAccent === accent"
            :aria-label="t(`settings.accents.${accent}`)"
            :title="t(`settings.accents.${accent}`)"
            @click="setThemeAccent(accent)"
          >
            <AppMotif :accent="accent" :active="themeAccent === accent" />
            <span>{{ t(`settings.accents.${accent}`) }}</span>
            <AppIcon v-if="themeAccent === accent" name="check" class="chosen" />
          </button>
        </div>
      </div>
    </section>
    <section class="panel">
      <h2 class="section-title">{{ t('settings.modUpdates') }}</h2>
      <div class="setting-row">
        <div>
          <label for="mod-auto-check">{{ t('settings.autoCheck') }}</label>
          <p id="mod-auto-hint" class="muted small">{{ t('settings.autoCheckHint') }}</p>
        </div>
        <input id="mod-auto-check" v-model="mods.autoCheck" type="checkbox" role="switch" aria-describedby="mod-auto-hint" />
      </div>
    </section>
    <section class="panel">
      <h2 class="section-title">{{ t('nexus.apiKeySection') }}</h2>
      <div class="setting-row">
        <div>
          <label for="nexus-key">{{ t('nexus.apiKeyLabel') }}</label>
          <p id="nexus-key-hint" class="muted small">{{ t('nexus.apiKeyHint') }}</p>
        </div>
        <AppField
          id="nexus-key"
          v-model="apiKey"
          type="password"
          :disabled="nexus.busy"
          aria-describedby="nexus-key-hint"
        />
      </div>
      <div class="actions nexus-actions">
        <button :disabled="nexus.busy || !apiKey.trim()" @click="saveKey">{{ t('nexus.apiKeySave') }}</button>
        <span v-if="nexus.hasKey" class="muted small">{{ t('nexus.apiKeyStored') }}</span>
      </div>
      <AppProgress v-if="nexus.activity === 'key'" :label="t('nexus.apiKeySave')" />
      <div v-if="nexus.error" class="notice error" role="alert">{{ errorText(nexus.error.code) }}</div>
    </section>
    <section class="panel">
      <h2 class="section-title">{{ t('settings.about') }}</h2>
      <div class="card-heading"><span class="section-mark"><AppIcon name="leaf" /></span><strong>Lingrid</strong></div>
      <p class="muted small">{{ t('shell.tagline') }}</p>
    </section>
  </section>
</template>

<style scoped>
.setting-label { font: var(--type-label); }
.choices {
  position: relative;
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  background: var(--bg-subtle);
  border-radius: var(--shape-full);
  padding: var(--space-1);
  max-width: 100%;
}
.choices::before {
  content: '';
  position: absolute;
  inset: 4px auto 4px 4px;
  width: calc((100% - 8px) / 3);
  background: var(--accent);
  border-radius: inherit;
  transform: translateX(calc(var(--mode) * 100%));
  transition: transform var(--duration-page) var(--ease-standard);
}
.choices button { background: transparent; padding-inline: var(--space-3); border: none; color: var(--text-muted); }
.choices button[aria-pressed="true"] { color: var(--accent-contrast); }
.swatches {
  flex: 1 0 100%;
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--space-3);
  margin-top: var(--space-2);
}
.swatch-forest { --ink: var(--forest); --pastel: #c1e6bd; }
.swatch-ocean { --ink: var(--ocean); --pastel: #bfe6fd; }
.swatch-violet { --ink: var(--violet); --pastel: #deceff; }
.swatch-amber { --ink: var(--amber); --pastel: #ffe2a3; }
.swatches .swatch {
  --tile: color-mix(in srgb, var(--pastel) 75%, var(--bg-panel));
  padding: var(--space-4) var(--space-1) var(--space-3);
  flex-direction: column;
  border: 0;
  border-radius: var(--shape-panel);
  isolation: isolate;
  background: transparent;
  color: var(--text);
  transition: transform var(--duration-medium) var(--ease-spatial);
}
:root[data-theme='dark'] #app:not(.theme-reveal) .swatch, #app[data-theme='dark'] .swatch,
.theme-snapshot[data-theme='dark'] .swatch { --tile: color-mix(in srgb, var(--ink) 18%, var(--bg-panel)); }
.swatch::before, .swatch::after {
  content: '';
  position: absolute;
  inset: 0;
  z-index: -1;
  background: var(--tile);
  border-radius: var(--shape-panel);
  transition: opacity var(--duration-medium) var(--ease-standard);
}
.swatch::after {
  border-radius: 48px;
  box-shadow: inset 0 0 0 2px var(--ink);
  opacity: 0;
}
.swatch.active::before { opacity: 0; }
.swatch.active::after { opacity: 1; }
.swatch .motif { width: clamp(60px, 8vw, 96px); height: auto; color: var(--ink); transition: transform var(--duration-medium) var(--ease-spatial); }
.swatch:hover .motif { transform: scale(1.08) rotate(-5deg); }
.swatch .chosen {
  position: absolute;
  inset: 14px 16px auto auto;
  border-radius: 50%;
  padding: 3px;
  width: 22px;
  height: 22px;
  color: var(--accent-contrast);
  background: var(--ink);
}
.nexus-actions { margin-top: var(--space-4); align-items: center; }
.setting-row > .field { width: 240px; max-width: 100%; }
@media (max-width: 900px) {
  .choices { flex: 1 0 100%; }
  .choices:lang(ja) button { padding-inline: var(--space-1); }
  .choices:lang(ja) svg { display: none; }
  .swatches { gap: var(--space-2); }
  .swatch::after { border-radius: 36px; }
  .swatch .chosen { inset: 10px 12px auto auto; width: 18px; height: 18px; }
}
@media (max-width: 560px) {
  .swatches { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .choices button { padding-inline: var(--space-1); }
  .choices svg { display: none; }
}
</style>
