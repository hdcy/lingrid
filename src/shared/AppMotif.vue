<script setup lang="ts">
import type { ThemeAccent } from './theme';

defineProps<{ accent: ThemeAccent; active?: boolean }>();
</script>

<template>
  <span class="motif" :class="{ active, sea: accent === 'ocean' }" aria-hidden="true">
    <span :class="accent">
      <svg viewBox="0 0 100 100" focusable="false" fill="currentColor">
        <g v-if="accent === 'forest'">
          <path d="M50 90V29" stroke="currentColor" stroke-width="4" stroke-linecap="round" />
          <path d="M50 42Q29 24 50 5Q71 24 50 42M48 63Q19 62 16 35Q45 35 48 63M52 84Q82 84 87 56Q57 56 52 84" />
          <path opacity=".6" d="M52 58Q80 56 82 29Q56 29 52 58M48 86Q18 85 12 58Q43 58 48 86" />
          <path d="M26 10q0 9 8 9-8 0-8 9 0-9-8-9 8 0 8-9" />
        </g>
        <g v-else-if="accent === 'ocean'">
          <circle cx="44" cy="36" r="24" fill="#ffdb84" />
          <path d="M78 12q0 10 9 10-9 0-9 10 0-10-9-10 9 0 9-10" />
        </g>
        <g v-else-if="accent === 'violet'">
          <ellipse v-for="i in 10" :key="i" cx="50" cy="25" rx="10" ry="20" :opacity="i % 2 ? 1 : .72"
            :transform="`rotate(${i * 36} 50 50)`" />
          <g fill="var(--tile)">
            <rect v-for="i in 10" :key="i" x="48" y="13" width="4" height="14" rx="2" :transform="`rotate(${i * 36} 50 50)`" />
            <circle cx="50" cy="50" r="14" />
          </g>
          <path d="M50 39q0 11 11 11-11 0-11 11 0-11-11-11 11 0 11-11" />
        </g>
        <g v-else>
          <rect v-for="i in 12" :key="i" x="46" y="3" width="8" height="19" rx="4" :opacity="i % 2 ? 1 : .6"
            :transform="`rotate(${i * 30} 50 50)`" />
          <circle cx="50" cy="50" r="20" fill="#ffce52" stroke="currentColor" stroke-width="5" />
        </g>
      </svg>
    </span>
    <span v-if="accent === 'ocean'" class="waves">
      <svg viewBox="0 0 100 100" focusable="false" stroke="currentColor" stroke-width="9" fill="none">
        <path v-for="i in 3" :key="i" :opacity="1 - (i - 1) * .17"
          :transform="`translate(0 ${i * 16 + 28})`" d="M-50 0q12 -10 25 0t25 0t25 0t25 0t25 0t25 0t25 0t25 0" />
      </svg>
    </span>
  </span>
</template>

<style scoped>
/* Compositing an HTML layer avoids repainting SVG paths on every frame. */
.motif { display: block; position: relative; aspect-ratio: 1; }
.motif > span, .motif svg { display: block; width: 100%; height: 100%; }
.forest { transform-origin: 50% 90%; }
.sea { clip-path: circle(46%); }
.waves { position: absolute; inset: 0; }
.waves svg { overflow: visible; }
.active .forest { animation: grow var(--duration-theme) var(--ease-spatial); }
.active .waves { animation: flow var(--duration-theme) var(--ease-standard); }
.active .violet { animation: bloom var(--duration-theme) var(--ease-spatial); }
.active .amber { animation: spin var(--duration-theme) var(--ease-spatial); }
@keyframes grow { from { transform: rotate(-12deg) scale(.6); } }
@keyframes flow { from { transform: translate(-50%, 10%); } }
@keyframes bloom { from { transform: rotate(-36deg) scale(.55); } }
@keyframes spin { from { transform: rotate(-90deg); } }
</style>
