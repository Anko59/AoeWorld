// What the seat symbols say and how much room they take. Pure, so the text and
// the placement rules are unit tested apart from the canvas.

// Medallion diameter in CSS px, and the hammer disc at a work site.
export const SEAT_SIZE = 32;
export const SITE_SIZE = 22;
// A Steward's headcount cap when its report does not say (the design cap).
export const DEFAULT_CAP = 100;
// Seat anchors, CSS px from the building centre: the Steward sits upper left
// of its Town Center, the Vassal upper right of its Castle.
export const ANCHOR = { steward: [-28, -14], vassal: [28, -14] };
export const CHIP_HEIGHT = 15;
const CHIP_GAP = 3;

// "68/100": residents over the headcount cap. An unknown census shows "?".
export const stewardChip = (residents, cap) =>
  `${residents >= 0 ? residents : '?'}/${cap > 0 ? cap : DEFAULT_CAP}`;

// Georgia bold 10 px: digits and lowercase average about 6 px. Placement and
// drawing share this estimate, so no frame measures text.
export const chipWidth = text => Math.ceil(text.length * 6 + 10);

// BuildingKind discriminants of Rust `BuildingKind` the Vassal builds.
const NAMES = ['town center', 'house', 'lumber camp', 'mining camp', 'mill', 'farm', 'barracks',
  'walls', 'outpost', 'dock', 'archery range', 'stable', 'blacksmith', 'market', 'tower', 'gate',
  'castle', 'monastery', 'university', 'siege workshop', 'bridge', 'walls', 'gate', 'road',
  'wonder', 'fish trap', 'tower', 'keep'];

// The wire carries the kind of the Vassal's current work and its tile, not a
// destination name: "road to Elden" is only "road" until the report names it.
export const workLabel = code => NAMES[code] ?? 'works';

// Screen box of a seat symbol around its centre: the 32 px medallion, and under
// it a chip when there is one. Returns what `space.place` takes.
export function seatBox(size, text) {
  const half = Math.max(size / 2, text ? chipWidth(text) / 2 : 0);
  return { half, above: size / 2, below: size / 2 + (text ? CHIP_GAP + CHIP_HEIGHT : 0) };
}

// A parsed seat record (see crates/client/src/playground_game/strategic/seats.rs).
export const SEAT_FIELDS = 10;
export function parseSeats(values) {
  const rows = [];
  for (let at = 0; at + SEAT_FIELDS <= values.length; at += SEAT_FIELDS) {
    const [role, building, unit, x, y, a, b, c, d] = Array.from(values.slice(at, at + SEAT_FIELDS));
    if (![building, unit, x, y].every(Number.isFinite)) continue;
    rows.push(role === 1
      ? { vassal: true, building, unit, x, y, work: a >= 0 ? { kind: a, x: b + .5, y: c + .5, count: d } : null }
      : { vassal: false, building, unit, x, y, chip: stewardChip(a, b) });
  }
  return rows;
}
