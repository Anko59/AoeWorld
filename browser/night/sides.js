// The two sides of a stop: their colours, their names on the ground and their men.
import {
  DIM,
  HEIGHT,
  TEXT,
  WIDTH,
  css,
  film,
  label,
  light,
  panel,
  pen,
  write,
} from "./brush.js";
import { around, close, sides } from "./stops.js";

/// The colours of a stop: of two sides that look alike the second one is shown pale or dark.
export function apart(at, stop) {
  const { notes, head, colours } = film;
  const [one, other] = sides(notes[at], stop.cell, head.columns);
  if (!other) return colours;
  const mine = light(colours[one[0]]);
  const far = light(colours[other[0]]).reduce(
    (sum, value, k) => sum + Math.abs(value - mine[k]),
    0,
  );
  if (far > 200) return colours;
  const bright = mine.reduce((sum, value) => sum + value, 0) > 520;
  return colours.with(other[0], bright ? [40, 110, 255] : [245, 245, 245]);
}

/// Where a realm's men stand on the picture round a stop: their middle, highest and lowest.
function spread(at, stop, realm, on) {
  const { notes, head } = film;
  const { columns } = head;
  const known = close(notes[at], stop.cell, columns);
  // The notes give single men in tenths of a tile, groups by squares of 16 tiles.
  let men = (known?.units ?? [])
    .filter((unit) => unit[1] === realm)
    .map((unit) => on(unit[2] / 160, unit[3] / 160));
  if (!men.length) {
    const near = new Set(around(stop.cell, columns));
    men = notes[at].men
      .filter(([cell, owner]) => owner === realm && near.has(cell))
      .map(([cell]) =>
        on((cell % columns) + 0.5, Math.floor(cell / columns) + 0.5),
      );
  }
  if (!men.length)
    men = [
      on((stop.cell % columns) + 0.5, Math.floor(stop.cell / columns) + 0.5),
    ];
  const part = (k, of) => {
    const line = men.map((one) => one[k]).sort((a, b) => a - b);
    return line[Math.floor((line.length - 1) * of)];
  };
  // A square is drawn as a crowd round its middle.
  const wide = known ? 0 : 60;
  return {
    x: part(0, 0.5),
    top: part(1, 0.03) - wide,
    low: part(1, 0.97) + wide,
  };
}

/// Who stands at the place of a stop: their names on the ground, and their men
/// in a plaque above.
export function near(at, stop, on, shown) {
  const { notes, head, told } = film;
  const colours = stop.battle ? stop.colours : film.colours;
  const { columns } = head;
  const who = sides(notes[at], stop.cell, columns).slice(0, 2);
  pen.save();
  pen.globalAlpha = shown;
  const names = who.length ? who.map(([realm]) => realm) : [stop.realm];
  const spots = names.map((realm) => ({
    realm,
    ...spread(at, stop, realm, on),
  }));
  // The realm further up is named above its men, the other one below: no name covers the fight.
  stop.upper ??= spots.reduce((a, b) =>
    a.top + a.low <= b.top + b.low ? a : b,
  ).realm;
  stop.named ??= new Map();
  for (const { realm, x, top, low } of spots) {
    const to = [
      Math.max(480, Math.min(WIDTH - 260, x)),
      realm === stop.upper
        ? Math.max(110, top - 34)
        : Math.min(HEIGHT - 100, low + 34),
    ];
    // A name follows its men gently: the notes jump, a name must not.
    const was = stop.named.get(realm) ?? to;
    const spot = to.map((value, k) => was[k] + (value - was[k]) * 0.12);
    stop.named.set(realm, spot);
    label(told.name(realm), ...spot, 31, css(light(colours[realm])));
  }
  if (stop.battle && who.length === 2) {
    const [own, other] = who;
    const parts = [
      [told.name(own[0]), css(light(colours[own[0]])), 25],
      [own[1].toLocaleString("en"), TEXT, 29],
      ["against", DIM, 20],
      [other[1].toLocaleString("en"), TEXT, 29],
      [told.name(other[0]), css(light(colours[other[0]])), 25],
    ];
    const wide = parts.map(([text, , size]) => {
      pen.font = `bold ${size}px Libertine`;
      return pen.measureText(text).width + 15;
    });
    const width = wide.reduce((sum, part) => sum + part, 0) + 25;
    let left = WIDTH / 2 - width / 2;
    panel(left, 20, width, 52);
    left += 20;
    for (const [k, [text, colour, size]] of parts.entries()) {
      write(text, left, 47, size, colour, { bold: true });
      left += wide[k];
    }
  }
  pen.restore();
}
