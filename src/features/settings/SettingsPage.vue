<script setup lang="ts">
import { onDeactivated, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import { languages, setLocale } from '../../i18n';
import AppField from '../../shared/AppField.vue';
import AppIcon from '../../shared/AppIcon.vue';
import AppMotif from '../../shared/AppMotif.vue';
import AppProgress from '../../shared/AppProgress.vue';
import { setThemeAccent, setThemeMode, themeAccent, themeAccents, themeMode, themeModes, type ThemeMode } from '../../shared/theme';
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

const wave = ref<{ id: number; origin: string }>();
let sequence = 0;
onDeactivated(() => { wave.value = undefined; });

function chooseMode(mode: ThemeMode, event: MouseEvent) {
  if (mode !== themeMode.value && !document.documentElement.hasAttribute('data-reduced-motion')) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    wave.value = { id: ++sequence, origin: `${box.x + box.width / 2}px ${box.y + box.height / 2}px` };
  }
  setThemeMode(mode);
}
</script>

<template>
  <section class="page">
    <Teleport to="body">
      <span v-if="wave" :key="wave.id" class="theme-wave" aria-hidden="true"
        :style="{ '--origin': wave.origin }" @animationend="wave = undefined"></span>
    </Teleport>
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
.theme-wave {
  position: fixed;
  inset: 0;
  pointer-events: none;
  z-index: 2;
  background: var(--accent-soft);
  animation: reveal var(--duration-theme) var(--ease-standard) both;
}
@keyframes reveal {
  from { clip-path: circle(0 at var(--origin)); opacity: .65; }
  to { clip-path: circle(145vmax at var(--origin)); opacity: 0; }
}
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
  background: var(--tile);
  color: var(--text);
  transition: transform var(--duration-medium) var(--ease-spatial), border-radius var(--duration-medium) var(--ease-standard);
}
:root[data-theme='dark'] .swatch { --tile: color-mix(in srgb, var(--ink) 18%, var(--bg-panel)); }
.swatch .motif { width: clamp(60px, 8vw, 96px); height: auto; color: var(--ink); transition: transform var(--duration-medium) var(--ease-spatial); }
.swatch:hover .motif { transform: scale(1.08) rotate(-5deg); }
.swatch.active { border-radius: 48px; box-shadow: inset 0 0 0 2px var(--ink); }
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
  .swatch.active { border-radius: 36px; }
  .swatch .chosen { inset: 10px 12px auto auto; width: 18px; height: 18px; }
}
@media (max-width: 560px) {
  .swatches { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .choices button { padding-inline: var(--space-1); }
  .choices svg { display: none; }
}
</style>
