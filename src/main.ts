import { createApp } from "vue";
import App from "./App.vue";
import { createPinia } from 'pinia';
import { i18n } from './i18n';
import { router } from './app/router';
import './shared/theme';

// WebKitGTK can update matchMedia without reapplying existing CSS media rules.
const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
const syncMotion = () => document.documentElement.toggleAttribute('data-reduced-motion', reducedMotion.matches);
syncMotion();
reducedMotion.addEventListener('change', syncMotion);

createApp(App).use(createPinia()).use(i18n).use(router).mount("#app");
