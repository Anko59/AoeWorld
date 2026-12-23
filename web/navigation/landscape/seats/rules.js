// What the seat records of the client say. Pure, so it is unit tested apart
// from the canvas.

// BuildingKind discriminants of Rust `BuildingKind` the Vassal builds.
const NAMES = ['town center', 'house', 'lumber camp', 'mining camp', 'mill', 'farm', 'barracks',
  'walls', 'outpost', 'dock', 'archery range', 'stable', 'blacksmith', 'market', 'tower', 'gate',
  'castle', 'monastery', 'university', 'siege workshop', 'bridge', 'walls', 'gate', 'road',
  'wonder', 'fish trap', 'tower', 'keep'];

// The wire carries the kind of the Vassal's current work, not a destination
// name: "road to Elden" is only "road" until the report names it.
export const workLabel = code => NAMES[code] ?? 'works';

// A parsed seat record (see crates/client/src/playground_game/strategic/seats.rs).
export const SEAT_FIELDS = 10;
export function parseSeats(values) {
  const rows = [];
  for (let at = 0; at + SEAT_FIELDS <= values.length; at += SEAT_FIELDS) {
    const [role, building, unit, x, y, kind, ...income] = Array.from(values.slice(at, at + SEAT_FIELDS));
    if (![building, unit, x, y].every(Number.isFinite)) continue;
    rows.push({ role: ['Steward', 'Vassal', 'Governor'][role], selected: role !== 2 && income[3] === 1, building, unit, x, y, work: role === 1 && kind >= 0 ? { kind } : null,
      ...role === 2 && { stewards: kind, income } });
  }
  return rows;
}
