// Far view, Map and Markers LOD: the Steward domain as an area and the seats of
// your Stewards and Vassals as medallions (#2004, option D5 of the hierarchy
// design). Steward: medallion beside its Town Center with a "residents/cap" chip.
// Vassal: medallion beside its Castle and, while it builds, a dashed line to the
// site with a hammer disc and the kind of work.
import { createDomains } from '/navigation/landscape/seats/domain.js';
import { drawChip, drawMedallion, medallionsReady } from '/navigation/landscape/seats/medallion.js';
import {
  ANCHOR, SEAT_SIZE, SITE_SIZE, chipWidth, parseSeats, seatBox, workLabel,
} from '/navigation/landscape/seats/rules.js';

const GOLD = '#e2b84a', WORK = '#d9a35a', WORK_DASH = [5, 4];
// Space ids of the seat symbols; kind 'seat' in the layout contract.
const STEWARD_ID = -6, VASSAL_ID = -7, SITE_ID = -8;

export function initSeats(changed) {
  const domains = createDomains();
  let rows = [];
  void medallionsReady.then(changed);
  return {
    update(values) {
      rows = parseSeats(values);
      domains.seats(rows);
      return true;
    },
    zone: domains.zone,
    reset() { rows = []; domains.reset(); },
    // Under armies and bases: call before settlements are drawn.
    drawDomains(context, state, scale, project) {
      return domains.draw(context, state.slice(2, 7), 1 / scale, project);
    },
    // Medallions, chips and the Vassal's work line, after the layout grid holds
    // the buildings and army symbols; `marks` receives what was drawn.
    draw(context, project, width, height, scale, space, colour, marks) {
      const u = 1 / scale;
      marks.length = 0;
      context.save();
      context.setTransform(1, 0, 0, 1, 0, 0);
      for (const row of rows) {
        const [bx, by] = project([row.x, row.y]);
        if (bx < -80 || by < -80 || bx > width + 80 || by > height + 80) continue;
        const [dx, dy] = ANCHOR[row.vassal ? 'vassal' : 'steward'];
        const chip = row.vassal ? '' : row.chip;
        const box = seatBox(SEAT_SIZE, chip);
        const spot = space.place(bx * scale + dx, by * scale + dy, box.half, box.above, box.below,
          row.vassal ? VASSAL_ID : STEWARD_ID, 'seat');
        if (!spot) continue;
        const x = spot[0] * u, y = spot[1] * u;
        let site = null;
        if (row.work) {
          const label = workLabel(row.work.kind);
          const [wx, wy] = project([row.work.x, row.work.y]);
          const sbox = seatBox(SITE_SIZE, label);
          const at = space.place(wx * scale, wy * scale, sbox.half, sbox.above, sbox.below, SITE_ID, 'seat');
          if (at) site = { x: at[0] * u, y: at[1] * u, label };
        }
        if (site) {
          context.setLineDash(WORK_DASH.map(n => n * u));
          context.strokeStyle = WORK; context.lineWidth = 2 * u; context.lineCap = 'butt';
          context.beginPath(); context.moveTo(x, y); context.lineTo(site.x, site.y); context.stroke();
          context.setLineDash([]);
          drawMedallion(context, site.x, site.y, SITE_SIZE, 'works', true, colour, u);
          drawChip(context, site.x, site.y + (SITE_SIZE / 2 + 3 + 7.5) * u, site.label, chipWidth(site.label), GOLD, u);
          marks.push({ role: 'site', x: site.x * scale, y: site.y * scale, chip: site.label });
        }
        drawMedallion(context, x, y, SEAT_SIZE, row.vassal ? 'vassal' : 'steward', true, colour, u);
        if (chip) drawChip(context, x, y + (SEAT_SIZE / 2 + 3 + 7.5) * u, chip, chipWidth(chip), GOLD, u);
        marks.push({ role: row.vassal ? 'vassal' : 'steward', x: spot[0], y: spot[1], chip,
          line: !!site });
      }
      context.restore();
      return marks.length;
    },
    get domains() { return domains.count; },
  };
}
