<script setup lang="ts">
defineProps<{ label: string; value?: number | null }>();
</script>

<template>
  <div class="progress" role="progressbar" :aria-label="label" :aria-valuenow="value ?? undefined">
    <span v-if="value != null" :style="{ transform: `scaleX(${value / 100})` }"></span>
    <span v-else class="indeterminate"></span>
  </div>
</template>

<style scoped>
.progress {
  height: 6px;
  margin-top: var(--space-3);
  border-radius: var(--shape-full);
  background: var(--bg-subtle);
  overflow: hidden;
}
span {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
  transform-origin: left;
  transition: transform var(--duration-medium) var(--ease-standard);
}
.indeterminate { animation: travel 1.4s ease-in-out infinite; }
:root[data-reduced-motion] .indeterminate {
  animation: none;
  background: repeating-linear-gradient(110deg, var(--accent) 0 8px, transparent 8px 12px);
}
@keyframes travel {
  from { transform: translateX(-25%) scaleX(.25); }
  50% { transform: translateX(22%) scaleX(.56); }
  to { transform: translateX(100%) scaleX(.25); }
}
</style>
