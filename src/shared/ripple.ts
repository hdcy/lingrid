/** Delegated presses keep list rows free of per-button listeners or timers. */
export function ripple(event: PointerEvent | KeyboardEvent) {
  if (document.documentElement.hasAttribute('data-reduced-motion') || !(event.target instanceof Element)) return;
  const button = event.target.closest<HTMLElement>('button:enabled, .button-link, .nav-item');
  if (!button) return;
  const keyboard = event instanceof KeyboardEvent;
  if (keyboard) {
    if (event.repeat || (event.key !== 'Enter' && !(event.key === ' ' && button.matches('button')))) return;
  } else if (!event.isPrimary || event.button !== 0) return;

  const rect = button.getBoundingClientRect();
  const x = keyboard ? rect.width / 2 : event.clientX - rect.left;
  const y = keyboard ? rect.height / 2 : event.clientY - rect.top;
  const r = Math.hypot(Math.max(x, rect.width - x), Math.max(y, rect.height - y));
  const ink = document.createElement('span');
  ink.className = 'ripple';
  ink.style.cssText = `left:${x - r}px;top:${y - r}px;width:${2 * r}px;height:${2 * r}px`;
  ink.onanimationend = ink.onanimationcancel = () => ink.remove();
  button.append(ink);
}
