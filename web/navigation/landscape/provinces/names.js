// What the map calls a province, for text the simulation words with its number
// (the chronicle and the herald slips, #1584). Only the larger provinces carry a
// label, so one without is named after the nearest that does.
let map = null, version = 0, named = null;

// The province view: its labels, the id grid and that grid's size.
export function setProvinceMap(next) {
  map = next;
  named = null;
  version++;
}
// Changes when the names do, for text already on screen.
export const provinceNamesVersion = () => version;

// The province id at a tile of a map `side` tiles wide; 0 when there is none.
export function provinceAt(x, y, side) {
  if (!map || !(side > 0)) return 0;
  const cell = at => Math.max(0, Math.min(map.samples - 1, Math.floor(at * map.samples / side)));
  return map.grid[cell(y) * map.samples + cell(x)];
}

// Province id -> name: the label standing on that province's ground.
function byId(side) {
  if (named?.side === side) return named.names;
  const names = new Map();
  const { labels, grid, samples } = map;
  for (const { at, name } of side > 0 ? labels : []) {
    const id = grid[Math.floor(at.y * samples / side) * samples + Math.floor(at.x * samples / side)];
    if (id && !names.has(id)) names.set(id, name);
  }
  named = { side, names };
  return names;
}

export function provinceWords(text, tile, side) {
  if (!map?.labels.length) return text;
  return text.replace(/\b(?:(in|of) )?[Pp]rovince (\d+)/g, (whole, word, id) => {
    const own = byId(side).get(Number(id));
    if (own) return word ? `${word} ${own}` : own;
    if (!tile) return whole;
    const far = label => (label.at.x - tile.x) ** 2 + (label.at.y - tile.y) ** 2;
    const near = map.labels.reduce((best, label) => (far(label) < far(best) ? label : best));
    return word ? `near ${near.name}` : `The province near ${near.name}`;
  });
}
