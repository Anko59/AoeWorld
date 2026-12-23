import { names, trainingKinds } from '/interface/menu/catalog.js';
import units from '/interface/menu/units.js';

const lifetime = 120_000;
const rows = 4;
const number = new Intl.NumberFormat();
const SETTLE_MS = 5000; // after a reset the stream fills in: what shows up then was there
const CLUSTER = 40, CLUSTERS = 3; // tiles; sightings of one update that make one report each
// Ships are trained at a Dock.
// Bit 16 of a contact's kind: a fighting unit of a player at war with the viewer.
const KIND = 0xffff, HOSTILE = 0x10000;
const ship = kind => units[kind]?.[6]?.[0]?.[0] === 'Dock';

// Only last authorized locations survive a contact leaving the visible stream.
// `sighted(x, y, fleet, count)` hears of contacts that newly came into sight.
export function initContacts(sighted = () => {}) {
  const panel = document.createElement('section');
  panel.id = 'last-seen-units';
  panel.className = 'far-stone';
  panel.setAttribute('aria-labelledby', 'last-seen-title');
  panel.innerHTML = '<h2 id="last-seen-title">Units last seen</h2><ul></ul><p hidden></p>';
  const list = panel.querySelector('ul'), more = panel.querySelector('p');
  panel.hidden = true;
  (document.getElementById('side-rail') ?? document.body).append(panel);

  // The HUD sends four numbers per contact in unit ID order (the client's
  // BTreeMap). Its WASM view expires on return. Keep a packed copy and only
  // allocate history entries for units that actually leave sight.
  let current = new Float64Array(0), used = 0, observedAt = 0, revision = 0, rendered = '', quietUntil = -1, litUntil = 0;
  // A viewer who sees the whole map misses nobody: a unit that leaves the
  // stream is off the camera, not lost. What his own view lost waits for it.
  let everything = false;
  // Contacts of `values` that `current` lacked, grouped into a few reports. The
  // first seconds after a reset only tell what was in sight already.
  function arrivals(values) {
    const now = performance.now();
    if (quietUntil < 0) quietUntil = now + SETTLE_MS;
    if (now < quietUntil) return;
    let clusters = null, known = 0;
    for (let at = 0; at + 3 < values.length; at += 4) {
      const id = values[at], x = values[at + 1], y = values[at + 2];
      while (known < used && current[known] < id) known += 4;
      // A contact that left sight lately and returned is fog flicker, not news.
      if ((known < used && current[known] === id) || history.has(id)) continue;
      if (!(values[at + 3] & HOSTILE) || !Number.isFinite(x) || !Number.isFinite(y)) continue;
      clusters ??= [];
      const near = clusters.find(c => Math.hypot(c.x - x, c.y - y) <= CLUSTER);
      if (near) near.count++;
      else if (clusters.length < CLUSTERS) clusters.push({ x, y, count: 1, fleet: ship(values[at + 3] & KIND) });
    }
    if (clusters) for (const { x, y, fleet, count } of clusters) sighted(x, y, fleet, count);
  }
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
      current = new Float64Array(0);
      used = 0; quietUntil = -1; litUntil = 0;
      nextExpiry = Infinity;
      hide();
      revision++;
    },
    revision() {
      expire(performance.now());
      return revision;
    },
    // `watched` is the ground the detailed stream covers, [x0, y0, x1, y1]: a man
    // who drops out of it elsewhere was left behind by the camera, not lost.
    update(values, all = false, watched) {
      if (all !== everything) {
        everything = all;
        used = 0; quietUntil = -1;
        // The stream may still hold men seen only without the fog.
        litUntil = performance.now() + SETTLE_MS;
        revision++;
      }
      if (all) return;
      arrivals(values);
      let changed = false;
      const losing = performance.now() >= litUntil;
      for (let at = 0; history.size && at < values.length; at += 4) {
        if (history.delete(values[at])) changed = true;
      }
      // A corpse is present in the merge, so it retires the old sighting.
      // Its non-finite position can never seed a later report.
      let next = 0;
      for (let at = 0; at < used; at += 4) {
        const id = current[at];
        while (next < values.length && values[next] < id) next += 4;
        if (values[next] === id) continue;
        const x = current[at + 1], y = current[at + 2];
        if (!losing || !Number.isFinite(x) || !Number.isFinite(y)) continue;
        if (watched && !(x >= watched[0] && y >= watched[1] && x < watched[2] && y < watched[3])) continue;
        history.set(id, { world: [x, y], kind: current[at + 3] & KIND, time: observedAt });
        nextExpiry = Math.min(nextExpiry, observedAt + lifetime);
        changed = true;
      }
      used = values.length;
      // Leave room for arrivals while a camera moves, and give the space
      // back when a crowd leaves. Never retain a view into WASM memory.
      if (used > current.length || used * 2 < current.length) {
        current = new Float64Array(used + Math.floor(used / 4));
      }
      current.set(values);
      observedAt = performance.now();
      expire(observedAt);
      if (changed) revision++;
    },
    // Where units were last seen; the board draws them as faded armies.
    seen: () => everything ? [] : [...history.values()],
    // Lists the last seen units of the view beside it.
    list(project, width, height) {
      if (everything) { hide(); return 0; }
      const counts = new Map();
      let total = 0;
      for (const { world, kind } of history.values()) {
        const [x, y] = project(world);
        if (x < 0 || x >= width || y < 0 || y >= height) continue;
        total++;
        counts.set(kind, (counts.get(kind) ?? 0) + 1);
      }
      if (!total) { hide(); return 0; }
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
