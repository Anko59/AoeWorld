import { initOverlay } from '/navigation/minimap/overlay.js';

export function initFlares(layer, button, map, news) {
  const overlay = initOverlay(layer);
  const shown = new Map();
  let send, armed = false;

  function arm(next) {
    armed = next;
    button.setAttribute('aria-pressed', String(armed));
    map.classList.toggle('flare-cursor', armed);
    if (armed) news.textContent = 'Choose a point on the minimap to signal your allies.';
  }
  button.addEventListener('click', () => {
    arm(!armed);
    if (armed) map.focus();
  });
  document.addEventListener('keydown', event => {
    if (armed && event.key === 'Escape') {
      event.preventDefault();
      event.stopImmediatePropagation();
      arm(false);
      button.focus();
    }
  }, { capture: true });
  window.addEventListener('blur', () => arm(false));

  function place(point) {
    if (point) {
      send?.(...point);
      arm(false);
    }
  }
  return {
    bind(callback) { send = callback; },
    draw: overlay.draw,
    press(point, event) {
      if (!armed) return false;
      if (event.button === 0) place(point);
      else arm(false);
      return true;
    },
    keyboard(point, event) {
      if (!armed || ![' ', 'Enter'].includes(event.key)) return false;
      place(point);
      return true;
    },
    update(rows, ready) {
      button.disabled = !ready;
      if (!ready) arm(false);
      const active = new Set();
      for (let i = 0; i < rows.length; i += 4) {
        const [player, x, y, expires] = rows.subarray(i, i + 4);
        const key = `${player},${x},${y},${expires}`;
        active.add(key);
        if (shown.has(key)) continue;
        const mark = document.createElementNS(layer.namespaceURI, 'g');
        mark.setAttribute('data-allied-flare', String(player));
        mark.innerHTML = '<path class="flare-ink" d="M-5-5L5 5M-5 5L5-5"/><path class="flare-mark" d="M-5-5L5 5M-5 5L5-5"/>';
        overlay.add(mark, [x + .5, y + .5]);
        shown.set(key, mark);
        news.textContent = `Allied flare at ${x}, ${y}.`;
      }
      for (const [key, mark] of shown) {
        if (active.has(key)) continue;
        overlay.remove(mark);
        shown.delete(key);
      }
    },
  };
}
