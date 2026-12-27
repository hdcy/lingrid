<script setup lang="ts">
import { onBeforeUnmount, onDeactivated, onMounted, useId, useTemplateRef } from 'vue';

defineProps<{ title: string; description: string; confirmLabel: string; cancelLabel: string }>();
const emit = defineEmits<{ confirm: []; cancel: [] }>();
const dialog = useTemplateRef<HTMLDialogElement>('dialog');
const id = useId();

onMounted(() => dialog.value?.showModal());
onBeforeUnmount(() => dialog.value?.close());
// A cached page must not reopen an old destructive action on return.
onDeactivated(() => {
  dialog.value?.close();
  emit('cancel');
});
</script>

<template>
  <dialog ref="dialog" data-scroll :aria-labelledby="id" :aria-describedby="id + '-hint'" @cancel.prevent="emit('cancel')">
    <div class="scroll-track"><div class="scroll-layer">
      <h2 :id="id">{{ title }}</h2>
      <p :id="id + '-hint'" class="muted">{{ description }}</p>
      <slot />
      <div class="actions">
        <button type="button" autofocus @click="emit('cancel')">{{ cancelLabel }}</button>
        <button type="button" class="danger" @click="emit('confirm')">{{ confirmLabel }}</button>
      </div>
    </div></div>
  </dialog>
</template>

<style scoped>
dialog {
  width: min(440px, 100% - 2 * var(--space-4));
  max-height: calc(100% - 2 * var(--space-4));
  padding: var(--space-6);
  border: 0;
  border-radius: var(--shape-panel);
  background: var(--bg-panel);
  color: var(--text);
  overflow-wrap: anywhere;
}
dialog[open] { animation: enter var(--duration-medium) var(--ease-standard); }
dialog::backdrop { background: rgb(0 0 0 / 38%); }
h2 { margin: 0 0 var(--space-4); font: var(--type-title-large); }
.actions { justify-content: flex-end; margin-top: var(--space-6); }
@keyframes enter {
  from { opacity: 0; transform: translateY(12px) scale(.96); }
}
</style>
