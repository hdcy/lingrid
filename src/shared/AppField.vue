<script setup lang="ts">
import { useTemplateRef } from 'vue';
import { useI18n } from 'vue-i18n';
import AppIcon from './AppIcon.vue';

defineOptions({ inheritAttrs: false });
defineProps<{ type?: 'text' | 'search' | 'password'; disabled?: boolean }>();
const value = defineModel<string>({ required: true });
const input = useTemplateRef<HTMLInputElement>('input');
const { t } = useI18n();

function clearSearch() {
  value.value = '';
  input.value?.focus();
}
</script>

<template>
  <div class="field" :class="{ search: type === 'search', disabled }">
    <AppIcon v-if="type === 'search'" name="search" />
    <input ref="input" v-model="value" :type="type ?? 'text'" :disabled="disabled"
      dir="ltr" autocomplete="off" spellcheck="false" v-bind="$attrs" />
    <button v-if="type === 'search' && value" class="icon-button" type="button" :disabled="disabled"
      :aria-label="t('clearSearch')" :title="t('clearSearch')" @click="clearSearch">
      <AppIcon name="close" />
    </button>
  </div>
</template>

<style scoped>
.field {
  display: flex;
  align-items: center;
  min-width: 0;
  min-height: 40px;
  background: var(--bg-input);
  border: 1px solid var(--border-strong);
  border-radius: var(--shape-medium);
  padding-inline: var(--space-3);
}
.search {
  min-height: 48px;
  padding-inline: var(--space-4) var(--space-1);
  border-color: transparent;
  border-radius: var(--shape-full);
  background: var(--bg-subtle);
}
.search > svg { flex: none; width: 20px; height: 20px; color: var(--text-muted); margin-inline-end: var(--space-3); }
.field:hover:not(.disabled) { border-color: var(--accent); }
.field:focus-within { outline: 2px solid var(--focus); outline-offset: 1px; }
.disabled { opacity: .6; }
input {
  flex: 1;
  min-width: 0;
  align-self: stretch;
  padding: 0;
  font: var(--type-code);
  color: inherit;
  background: transparent;
  border: 0;
  outline: none;
  appearance: none;
}
.search input { font: var(--type-body); }
input::placeholder { color: var(--text-muted); opacity: 1; }
input::-webkit-search-cancel-button { display: none; }
</style>
