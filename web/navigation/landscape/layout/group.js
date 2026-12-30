import { declutter } from '/navigation/landscape/layout/declutter.js';

// The one grouping rule of the far view. Symbols of one lane and one side whose
// centres would stand closer than the lane's reach on screen are one symbol
// that carries the sum of what it stands for. Reach is in CSS px, so zooming
// out merges and zooming in splits; nothing is ever dropped.
export const REACH = { army: 130, worker: 190, manager: 180, base: 120, fight: 130, resource: 230 };
// Whose symbol it is: groups never mix your own men with anybody else's.
export const OWN = 0, OTHER = 1, FOE = 2, SEEN = 3;

// Groups change at fixed zoom steps and are sized for the outer edge of a step,
// so they hold still while the camera pans or zooms inside it.
const STEP = Math.log(1.25), BINS = 4, SIDES = 8, SPAN = 1 << 16, STRIDE = 400;
const bandOf = unit => Math.floor(Math.log(unit) / STEP + 1e-6);
const unitOf = band => Math.exp(band * STEP);

// Feed one borrowed { x, y (tiles), weight, side, ... } at a time. `open(item)` starts a group from
// an item, `join(group, item or group)` folds another one in and `size(group)`
// is the diameter its symbol needs. `unit` is CSS px per tile across the screen.
function groupItems(feed, reach, unit, { open, join, size = () => 0 }) {
  // World-anchored bins first: a crowd costs one lookup per item.
  const cell = reach / BINS / unit, bins = new Map();
  feed(item => {
    const key = (Math.floor(item.x / cell) * SPAN + Math.floor(item.y / cell)) * SIDES + item.side;
    const bin = bins.get(key);
    if (!bin) {
      const group = open(item);
      group.side = item.side; group.weight = item.weight;
      group.sumX = item.x * item.weight; group.sumY = item.y * item.weight;
      bins.set(key, group);
    } else fold(bin, item, item.x * item.weight, item.y * item.weight, join);
  });
  const discs = [];
  for (const group of bins.values()) discs.push(settle({ group, lane: group.side }, unit));
  const merge = (host, other) => {
    fold(host.group, other.group, other.group.sumX, other.group.sumY, join);
    settle(host, unit);
  };
  return declutter(discs, disc => Math.max(reach, size(disc.group)) / 2, merge).map(({ group }) => {
    group.x = group.sumX / group.weight; group.y = group.sumY / group.weight;
    return group;
  });
}

function fold(group, item, sumX, sumY, join) {
  join(group, item);
  group.weight += item.weight; group.sumX += sumX; group.sumY += sumY;
}

function settle(disc, unit) {
  const { sumX, sumY, weight } = disc.group;
  disc.weight = weight;
  disc.x = (sumX - sumY) / weight * unit; disc.y = (sumX + sumY) / weight * unit / 2;
  return disc;
}

// The groups of one lane around the view, kept until its data, the zoom step or
// the 400 px block under the centre of the view changes. Never a per-pan cost.
export function createLane(reach, rule) {
  let held = '', groups = [], revision = 0;
  return {
    get revision() { return revision; },
    // view: { cx, cy (tiles), unit, width, height (CSS px) }
    groups(source, version, view) {
      const band = bandOf(view.unit), unit = unitOf(band);
      const bx = Math.round((view.cx - view.cy) * unit / STRIDE), by = Math.round((view.cx + view.cy) * unit / 2 / STRIDE);
      const key = [version, band, bx, by, view.width, view.height].join();
      if (key === held) return groups;
      held = key; revision++;
      const mx = view.width / 2 + STRIDE + reach, my = view.height / 2 + STRIDE + reach;
      const near = (x, y) => Math.abs((x - y) * unit - bx * STRIDE) <= mx && Math.abs((x + y) * unit / 2 - by * STRIDE) <= my;
      // Large sources filter before opening an item. Keep the same window
      // for layers that return a list (e.g. battles and managers).
      const feed = add => {
        const items = source(near, add);
        if (items) for (const item of items) if (near(item.x, item.y)) add(item);
      };
      return groups = groupItems(feed, reach, unit, rule);
    },
    reset() { held = ''; groups = []; },
  };
}
