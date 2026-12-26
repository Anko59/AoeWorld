// The time and the camera of the night film. The game runs fast on the whole map; before each stop
// the camera goes down to it and the game slows, and afterwards both go back.
export const RATE = 25;
/// Seconds of the parts of a film.
export const TITLE = 3;
export const CLOSE = 6;
/// Seconds of the whole map, shared by the parts between the stops.
const MAP = 34;
const LEAST = 2.5;
const DOWN = 1.8;
const STAY = 6.4;
const UP = 1.5;
/// Notes that pass on the way down, at the place and on the way up.
const PASS = [16, 10, 16];
/// How far ahead of a stop's moment the camera is there.
const BEFORE = 4;
/// Two stops must be this many notes apart.
export const APART = PASS[0] + PASS[1] + PASS[2] + 10;

/// The parts of the film between title and close: seconds, notes and stop.
export function parts(stops, last) {
  const out = [];
  let from = 0;
  const all = stops.map((stop) => {
    const there = Math.max(PASS[0], Math.min(last, stop.at - BEFORE));
    const away = Math.min(last, there + PASS[1]);
    const back = Math.min(last, away + PASS[2]);
    return { stop, start: Math.max(0, there - PASS[0]), there, away, back };
  });
  const map = last - all.reduce((sum, one) => sum + one.back - one.start, 0);
  const run = (to) => {
    if (to <= from && all.length) return;
    const seconds = Math.max(LEAST, (MAP * (to - from)) / Math.max(1, map));
    out.push({ kind: "map", seconds, from, to });
  };
  for (const { stop, start, there, away, back } of all) {
    run(start);
    out.push({ kind: "down", seconds: DOWN, from: start, to: there, stop });
    out.push({ kind: "stay", seconds: STAY, from: there, to: away, stop });
    out.push({ kind: "up", seconds: UP, from: away, to: back, stop });
    from = back;
  }
  run(last);
  return out;
}

const ease = (u) => u * u * (3 - 2 * u);

/// Every picture of the film after its title: which note it shows (with a
/// fraction, between two notes), how near the camera is (0 to 1) and to what.
export function pictures(stops, last) {
  const out = [];
  for (const part of parts(stops, last)) {
    const count = Math.round(part.seconds * RATE);
    for (let n = 0; n < count; n++) {
      const u = n / count;
      const near = { map: 0, down: ease(u), stay: 1, up: 1 - ease(u) }[
        part.kind
      ];
      const said = part.kind === "stay" ? (n + 1) / RATE : 0;
      out.push({
        at: Math.min(last, part.from + (part.to - part.from) * u),
        near,
        stop: part.stop ?? null,
        said,
        left: (count - n) / RATE,
        drift: part.kind === "stay" ? u : part.kind === "up" ? 1 : 0,
      });
    }
  }
  return out;
}

/// When a sentence of the map is said: at the first picture of its note that
/// shows the whole map, long enough to be read. One that finds no room before
/// the next stop is left out.
export function sentences(lines, film, seconds) {
  const out = [];
  let free = 0;
  const long = seconds * RATE;
  for (const line of lines) {
    let from = film.findIndex((picture) => picture.at >= line.at);
    if (from < 0) continue;
    from = Math.max(from, free);
    while (from < film.length && film[from].stop) from++;
    const room = film.slice(from, from + long);
    if (room.length < long || room.some((picture) => picture.stop)) continue;
    // Told much later than it happened, it would be wrong beside the clock.
    if (film[from].at - line.at > 90) continue;
    out.push({ ...line, from, to: from + long });
    free = from + long;
  }
  return out;
}

/// What the camera shows: a place of the flat picture, in the middle of the
/// free part of the frame, and how much larger than on the whole map.
export function view(picture, middle, target) {
  if (!picture.near) return { x: middle[0], y: middle[1], zoom: 1, to: middle };
  const { near, drift } = picture;
  const zoom = target.zoom ** near * (1 + 0.1 * drift);
  // It aims at the place well before it is down there.
  const aim = Math.min(1, near * 1.5);
  const mix = (a, b, u) => a + (b - a) * u;
  return {
    x: mix(middle[0], target.x, aim),
    y: mix(middle[1], target.y, aim),
    zoom,
    to: [
      mix(middle[0], target.free[0], near),
      mix(middle[1], target.free[1], near),
    ],
  };
}
