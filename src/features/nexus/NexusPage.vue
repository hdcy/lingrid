<script setup lang="ts">
import { nextTick, onActivated, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import { useRoute } from 'vue-router';
import { openExternal } from '../../shared/ipc';
import AppField from '../../shared/AppField.vue';
import AppIcon from '../../shared/AppIcon.vue';
import AppProgress from '../../shared/AppProgress.vue';
import { useGameStore } from '../game/store';
import { useNexusStore } from './store';

const { t, te } = useI18n();
const game = useGameStore();
const nexus = useNexusStore();
const route = useRoute();
const query = ref('');
const nxmUrl = ref('');
const errorText = (code: string) => t(te(`errors.${code}`) ? `errors.${code}` : 'errors.unexpected');

// Whether a key is stored decides if downloading from a link can work at all.
void nexus.loadKeyStatus();

function search() {
  void nexus.search(query.value);
}

// KeepAlive reuses this page, including its old results and scroll position.
onActivated(async () => {
  const term = route.query.dependency;
  if (typeof term !== 'string' || nexus.busy) return;
  query.value = term;
  nexus.results = [];
  nexus.searched = false;
  if (term) search();
  await nextTick();
  document.getElementById('nexus-query')?.scrollIntoView({ block: 'center' });
});

function open(url: string) {
  void openExternal(url).catch(() => { nexus.error = { code: 'modPageUnavailable' }; });
}

function downloads(value: number | null): string {
  return value === null ? '' : value.toLocaleString();
}

/** A link that names a mod but no file: `nxm://…/mods/123` or the website URL. */
const MOD_LINK = /^(?:nxm:\/\/stardewvalley\/mods\/(\d+)|https?:\/\/(?:www\.)?nexusmods\.com\/stardewvalley\/mods\/(\d+))/i;

function installFromNxm() {
  const value = nxmUrl.value.trim();
  if (!value) return;
  // A link that only names the mod cannot be downloaded from — open its page instead so
  // the user can pick a file there.
  const page = MOD_LINK.exec(value);
  if (page && !/\/files\/\d+/.test(value)) {
    open(`https://www.nexusmods.com/stardewvalley/mods/${page[1] ?? page[2]}`);
    return;
  }
  const path = game.selectedPath;
  if (path) void nexus.install(path, value);
}
</script>

<template>
  <section class="page">
    <header class="page-heading">
      <h1>{{ t('nexus.title') }}</h1>
      <p class="muted">{{ t('nexus.description') }}</p>
    </header>

    <section class="panel" :aria-busy="nexus.activity === 'search'">
      <form class="search-form" role="search" @submit.prevent="search">
        <label for="nexus-query">{{ t('nexus.searchLabel') }}</label>
        <div class="path-form">
          <AppField
            id="nexus-query"
            v-model="query"
            type="search"
            :disabled="nexus.busy"
            :placeholder="t('nexus.searchPlaceholder')"
          />
          <button class="primary" type="submit" :disabled="nexus.busy">{{ t(nexus.activity === 'search' ? 'nexus.searching' : 'nexus.search') }}</button>
        </div>
      </form>
      <p class="muted small">{{ t('nexus.hint') }}</p>
      <AppProgress v-if="nexus.activity === 'search'" :label="t('nexus.searching')" />
    </section>

    <section class="panel" :aria-busy="nexus.activity === 'install'">
      <h2 class="section-title card-heading"><span class="section-mark"><AppIcon name="add" /></span>{{ t('nexus.nxmTitle') }}</h2>
      <p class="muted small">{{ t('nexus.nxmHint') }}</p>
      <form class="search-form" @submit.prevent="installFromNxm">
        <div class="path-form">
          <AppField
            v-model="nxmUrl"
            :disabled="nexus.busy"
            :placeholder="t('nexus.nxmPlaceholder')"
            :aria-label="t('nexus.nxmTitle')"
          />
          <button class="primary" type="submit" :disabled="nexus.busy || !nxmUrl.trim() || !game.selectedPath">
            {{ t(nexus.activity === 'install' ? 'nexus.installing' : 'nexus.nxmInstall') }}
          </button>
        </div>
      </form>
      <p v-if="!game.selectedPath" class="muted small">{{ t('mods.noGame') }}</p>
      <p v-else-if="!nexus.hasKey" class="warning small">{{ t('nexus.keyRequired') }}</p>
      <AppProgress v-if="nexus.activity === 'install'" :label="t('nexus.installing')" />
    </section>

    <div v-if="nexus.error" class="notice error" role="alert">
      {{ errorText(nexus.error.code) }}
      <details v-if="nexus.error.detail"><summary>{{ t('diagnostics') }}</summary><pre>{{ nexus.error.detail }}</pre></details>
    </div>
    <div v-if="nexus.notice === 'nexus.installedNotice'" class="notice success" role="status">
      <strong>{{ t('nexus.installedNotice') }}</strong>
      <p v-if="nexus.installed.length" class="small" dir="ltr">{{ nexus.installed.join(', ') }}</p>
    </div>

    <section v-if="nexus.results.length" class="result-grid" aria-live="polite">
      <article v-for="mod in nexus.results" :key="mod.modId" class="panel nexus-result">
        <div class="card-heading">
          <h2>{{ mod.name }}</h2>
          <span v-if="mod.version" class="badge">{{ mod.version }}</span>
        </div>
        <p class="muted small">
          <span v-if="mod.author">{{ t('mods.by', { author: mod.author }) }}</span>
          <span v-if="mod.downloads !== null"> · {{ t('nexus.downloads', { count: downloads(mod.downloads) }) }}</span>
          <span> · {{ t('nexus.id', { id: mod.modId }) }}</span>
        </p>
        <p v-if="mod.summary" class="small">{{ mod.summary }}</p>
        <div class="actions">
          <button :disabled="nexus.busy" @click="open(mod.url)">{{ t('nexus.open') }}<AppIcon name="arrow" /></button>
        </div>
      </article>
    </section>
    <section v-else-if="nexus.searched && !nexus.busy && !nexus.error" class="empty" role="status">
      <AppIcon name="search" />
      <h2>{{ t('nexus.empty') }}</h2>
      <p class="muted">{{ t('nexus.emptyHint') }}</p>
    </section>
  </section>
</template>

<style scoped>
.search-form { margin-top: 0; }
.result-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 320px), 1fr)); gap: var(--space-4); }
.nexus-result { display: flex; flex-direction: column; overflow-wrap: anywhere; margin: 0; }
.nexus-result .actions { margin-top: auto; padding-top: var(--space-3); }
</style>
