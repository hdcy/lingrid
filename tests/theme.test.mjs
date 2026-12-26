import { test } from 'node:test';
import assert from 'node:assert/strict';
import { nextTick } from 'vue';

// Install browser stubs before the theme module reads preferences and subscribes.
const saved = new Map();
const root = { dataset: {} };
const system = Object.assign(new EventTarget(), { matches: false });
globalThis.document = { documentElement: root };
globalThis.window = { matchMedia: () => system };
Object.defineProperty(globalThis, 'localStorage', {
  configurable: true,
  value: { getItem: key => saved.get(key) ?? null, setItem: (key, value) => saved.set(key, value) },
});
const { normalizeAccent, normalizeMode, resolvedMode, setThemeMode, setThemeAccent, themeAccents } =
  await import('../src/shared/theme.ts');

async function setSystemDark(matches) {
  system.matches = matches;
  system.dispatchEvent(new Event('change'));
  await nextTick();
}

test('system changes update the page without overwriting the selected mode', async () => {
  assert.deepEqual(root.dataset, { theme: 'light', accent: 'forest' });
  await setSystemDark(true);
  assert.equal(resolvedMode.value, 'dark');
  assert.equal(root.dataset.theme, 'dark');
  assert.equal(saved.has('lingrid.themeMode.v1'), false);

  setThemeMode('light');
  await nextTick();
  await setSystemDark(false);
  await setSystemDark(true);
  assert.equal(root.dataset.theme, 'light');
  assert.equal(saved.get('lingrid.themeMode.v1'), 'light');

  setThemeMode('system');
  await nextTick();
  assert.equal(root.dataset.theme, 'dark');
  await setSystemDark(false);
  assert.equal(root.dataset.theme, 'light');
  assert.equal(saved.get('lingrid.themeMode.v1'), 'system');
});

test('the selected accent persists through light and dark mode changes', async () => {
  setThemeAccent('ocean');
  await nextTick();
  for (const accent of themeAccents) {
    setThemeAccent(accent);
    for (const mode of ['dark', 'light']) {
      setThemeMode(mode);
      await nextTick();
      assert.deepEqual(root.dataset, { theme: mode, accent });
      assert.equal(saved.get('lingrid.themeAccent.v1'), accent);
    }
  }
});

test('an unknown stored mode falls back to following the system', () => {
  assert.equal(normalizeMode(null), 'system');
  assert.equal(normalizeMode('sepia'), 'system');
  assert.equal(normalizeMode(''), 'system');
  assert.equal(normalizeMode('light'), 'light');
  assert.equal(normalizeMode('dark'), 'dark');
  assert.equal(normalizeMode('system'), 'system');
});

test('an unknown stored accent falls back to the default palette', () => {
  assert.equal(normalizeAccent(null), 'forest');
  assert.equal(normalizeAccent('chartreuse'), 'forest');
  assert.equal(normalizeAccent('ocean'), 'ocean');
  assert.equal(normalizeAccent('violet'), 'violet');
  assert.equal(normalizeAccent('amber'), 'amber');
});
