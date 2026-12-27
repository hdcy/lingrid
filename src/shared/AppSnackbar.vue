<script setup lang="ts">
import { onBeforeUnmount, useTemplateRef, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import AppIcon from './AppIcon.vue';

const props = defineProps<{ message: string | null }>();
const emit = defineEmits<{ dismiss: [] }>();
const { t } = useI18n();
const bar = useTemplateRef<HTMLElement>('bar');
let timer: number | undefined;

function pause() {
  window.clearTimeout(timer);
}

function resume() {
  pause();
  if (props.message && !bar.value?.matches(':hover, :focus-within')) {
    timer = window.setTimeout(() => emit('dismiss'), 5000);
  }
}

watch(() => props.message, resume, { immediate: true, flush: 'post' });
onBeforeUnmount(pause);
</script>

<template>
  <div role="status" aria-atomic="true">
    <Transition name="snackbar">
      <div v-if="message" ref="bar" class="snackbar"
        @mouseenter="pause" @mouseleave="resume" @focusin="pause" @focusout="resume">
        <span>{{ message }}</span>
        <button type="button" class="icon-button" :aria-label="t('dismiss')" :title="t('dismiss')" @click="emit('dismiss')">
          <AppIcon name="close" />
        </button>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.snackbar {
  position: fixed;
  inset-inline: var(--space-4);
  bottom: calc(var(--space-8) + var(--space-4));
  z-index: 1;
  display: flex;
  align-items: center;
  gap: var(--space-4);
  width: fit-content;
  max-width: calc(100% - 2 * var(--space-4));
  margin-inline: auto;
  padding: var(--space-1) var(--space-1) var(--space-1) var(--space-4);
  background: var(--text);
  color: var(--bg-panel);
  border-radius: var(--shape-medium);
  overflow-wrap: anywhere;
}
.snackbar .icon-button { color: inherit; --focus: currentColor; }
.snackbar-enter-active, .snackbar-leave-active {
  transition: transform var(--duration-medium) var(--ease-standard), opacity var(--duration-medium) var(--ease-standard);
}
.snackbar-enter-from, .snackbar-leave-to { opacity: 0; transform: translateY(12px); }
</style>
