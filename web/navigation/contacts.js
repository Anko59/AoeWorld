import { names, trainingKinds } from '/interface/menu/catalog.js';

const lifetime = 120_000;
const rows = 4;
const markerStep = 32; // CSS pixels per map marker, independent of zoom and DPI.
const number = new Intl.NumberFormat();

// Only last authorized locations survive a contact leaving the visible stream.
export function initContacts() {
  const panel = document.createElement('section');
  panel.id = 'last-seen-units';
  panel.className = 'far-stone';
  panel.setAttribute('aria-labelledby', 'last-seen-title');
  panel.innerHTML = '<h2 id="last-seen-title">Units last seen</h2><ul></ul><p hidden></p>';
  const list = panel.querySelector('ul'), more = panel.querySelector('p');
  panel.hidden = true;
  document.body.append(panel);

  let current = new Map(), observedAt = 0, revision = 0, rendered = '';
  let nextExpiry = Infinity;
  const history = new Map();
  const hide = () => { if (!panel.hidden) panel.hidden = true; };
  function expire(now) {
    if (now < nextExpiry) return;
    nextExpiry = Infinity;
    for (const [id, contact] of history) {
      const expires = contact.time + lifetime;
      if (now >= expires) {
        history.delete(id);
        revision++;
      } else {
        nextExpiry = Math.min(nextExpiry, expires);
      }
    }
  }
  return {
    hide,
    reset() {
      history.clear();
      current.clear();
      nextExpiry = Infinity;
      hide();
      revision++;
    },
    revision() {
      expire(performance.now());
      return revision;
    },
    update(values) {
      const next = new Map();
      let changed = false;
      for (let at = 0; at + 3 < values.length; at += 4) {
        const id = values[at], x = values[at + 1], y = values[at + 2], kind = values[at + 3];
        // A visible corpse retires the old report without creating a new one.
        if (history.delete(id)) changed = true;
        if (Number.isFinite(x) && Number.isFinite(y)) next.set(id, { world: [x, y], kind });
        else current.delete(id);
      }
      for (const [id, contact] of current) {
        if (next.has(id)) continue;
        history.set(id, { ...contact, time: observedAt });
        nextExpiry = Math.min(nextExpiry, observedAt + lifetime);
        changed = true;
      }
      current = next;
      observedAt = performance.now();
      expire(observedAt);
      if (changed) revision++;
    },
    draw(context, project, width, height, scale) {
      if (!history.size || !(scale > 0)) { hide(); return 0; }
      const counts = new Map(), markers = new Map();
      const step = markerStep / scale, columns = Math.ceil(width / step);
      let total = 0;
      for (const { world, kind } of history.values()) {
        const [x, y] = project(world);
        if (x < 0 || x >= width || y < 0 || y >= height) continue;
        total++;
        counts.set(kind, (counts.get(kind) ?? 0) + 1);
        const cell = Math.floor(y / step) * columns + Math.floor(x / step);
        const mark = markers.get(cell);
        if (mark) {
          mark.x += x;
          mark.y += y;
          mark.units++;
        } else {
          markers.set(cell, { x, y, units: 1 });
        }
      }
      if (!total) { hide(); return 0; }
      context.save();
      context.strokeStyle = '#f09880';
      context.fillStyle = '#351a18d9';
      context.lineWidth = 1 / scale;
      context.setLineDash([3 / scale, 2 / scale]);
      const size = 10 / scale;
      for (const { x, y, units } of markers.values()) {
        const left = x / units - size / 2;
        const top = y / units - size / 2;
        context.fillRect(left, top, size, size);
        context.strokeRect(left, top, size, size);
      }
      context.restore();

      if (panel.hidden) panel.hidden = false;
      const shown = [...counts].sort(([a, n], [b, m]) => m - n || a - b).slice(0, rows);
      const remaining = total - shown.reduce((sum, [, count]) => sum + count, 0);
      const key = JSON.stringify([shown, remaining]);
      if (key !== rendered) {
        rendered = key;
        list.replaceChildren(...shown.map(([kind, count]) => {
          const row = document.createElement('li'), amount = document.createElement('strong');
          amount.textContent = number.format(count);
          row.append(names[trainingKinds[kind]] ?? 'Unknown unit', amount);
          return row;
        }));
        more.hidden = !remaining;
        more.textContent = '+' + number.format(remaining) + ' more units';
      }
      return total;
    },
  };
}
