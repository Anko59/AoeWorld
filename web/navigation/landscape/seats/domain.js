// The exact walking zone of the selected Steward or Vassal, in gold over the
// realm's one area. The client holds a zone as unordered boundary segments in
// tiles; they are chained into closed loops once, when the zone arrives.
import { chainLoops, traceLoop } from '/navigation/landscape/holdings/outline.js';

export const FILL = 'rgba(226,184,74,.22)';
export const EDGE = '#e2b84a';

export function createDomains() {
  const zones = new Map();
  let selected = new Set(), revision = 0;
  return {
    // Changes whenever the zones shown do.
    get revision() { return revision; },
    zone(id, edges) {
      revision++;
      if (!edges.length) { zones.delete(id); return; }
      const lines = [];
      for (let at = 0; at < edges.length; at += 4) lines.push([edges[at], edges[at + 1], edges[at + 2], edges[at + 3]]);
      const path = new Path2D();
      for (const loop of chainLoops(lines)) traceLoop(path, loop, 1);
      zones.set(id, path);
    },
    select(rows) {
      const next = new Set(rows.filter(row => row.selected).map(row => row.unit));
      if (next.size !== selected.size || [...next].some(id => !selected.has(id))) revision++;
      selected = next;
    },
    reset() { zones.clear(); selected.clear(); revision++; },
    draw(context, plane, zoom, u) {
      let shown = 0;
      context.save();
      plane();
      context.lineJoin = 'round'; context.lineWidth = 2.5 * u / (57 * zoom);
      context.fillStyle = FILL; context.strokeStyle = EDGE;
      for (const [id, path] of zones) {
        if (!selected.has(id)) continue;
        context.fill(path, 'evenodd'); context.stroke(path);
        shown++;
      }
      context.restore();
      return shown;
    },
  };
}
