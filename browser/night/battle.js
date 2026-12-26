// A battle seen from near: crowds of dots and sparks where they fight.
import { css, light, pen } from "./brush.js";

/// One dot of a near battle stands for so many men.
const DOT = 4;

/// A number that looks random and is the same in every picture.
const chance = (n) => {
  const x = Math.sin(n * 127.1 + 11.7) * 43758.5453;
  return x - Math.floor(x);
};

/// The groups of soldiers between two notes: the men of both, shared by time.
export function groups(notes, at, part) {
  const men = new Map();
  const next = notes[Math.min(at + 1, notes.length - 1)];
  for (const [note, share] of [
    [notes[at], 1 - part],
    [next, part],
  ])
    for (const [cell, owner, count] of note.men) {
      const key = `${cell} ${owner}`;
      const group = men.get(key) ?? { cell, owner, men: 0 };
      group.men += count * share;
      men.set(key, group);
    }
  return [...men.values()];
}

/// One group from near: a crowd of dots on its square, each realm on its own side.
export function crowd({ cell, owner, men }, { on, columns, colours, zoom }) {
  const x = cell % columns;
  const y = Math.floor(cell / columns);
  const count = Math.min(420, men / DOT);
  const colour = css(light(colours[owner]));
  pen.lineWidth = 0.7;
  pen.strokeStyle = "rgba(0,0,0,.75)";
  pen.fillStyle = colour;
  // A small group stands close together, a large one fills its square.
  const wide = Math.min(1.25, 0.35 + Math.sqrt(count) * 0.05);
  const lean = [chance(owner * 3.1) - 0.5, chance(owner * 7.7) - 0.5];
  for (let n = 0; n < count; n++) {
    const seed = cell * 13 + owner * 977 + n * 3;
    const across = chance(seed) + chance(seed + 1) - 1;
    const down = chance(seed + 2) + chance(seed + 5) - 1;
    const [left, top] = on(
      x + 0.5 + across * wide * 0.6 + lean[0] * 0.5,
      y + 0.5 + down * wide * 0.6 + lean[1] * 0.5,
    );
    pen.beginPath();
    pen.arc(left, top, 0.42 * zoom * Math.min(1, count - n), 0, 7);
    pen.fill();
    pen.stroke();
  }
}

/// Sparks and a glow where men fight, seen from near.
export function clash(cell, men, { on, columns, zoom, n }) {
  const [x, y] = [(cell % columns) + 0.5, Math.floor(cell / columns) + 0.5];
  const [left, top] = on(x, y);
  const size = Math.min(16, 5 + Math.sqrt(men) * 0.5) * zoom;
  const glow = pen.createRadialGradient(left, top, 0, left, top, size);
  const beat = 0.34 + 0.1 * Math.sin(n * 0.5 + cell);
  glow.addColorStop(0, `rgba(255,150,40,${beat})`);
  glow.addColorStop(1, "rgba(255,90,20,0)");
  pen.fillStyle = glow;
  pen.fillRect(left - size, top - size, size * 2, size * 2);
  const sparks = Math.min(26, 3 + Math.sqrt(men));
  pen.lineWidth = 1.8;
  pen.strokeStyle = "rgba(255,240,170,.95)";
  for (let k = 0; k < sparks; k++) {
    // Each spark lives four pictures, then another one flies elsewhere.
    const seed = cell * 7 + k * 31 + Math.floor((n + k) / 4) * 101;
    const [a, b] = on(
      x + (chance(seed) - 0.5) * 1.3,
      y + (chance(seed + 1) - 0.5) * 1.3,
    );
    const turn = chance(seed + 2) * 7;
    const long = 3 + chance(seed + 3) * 5;
    pen.beginPath();
    pen.moveTo(a, b);
    pen.lineTo(a + Math.cos(turn) * long, b + Math.sin(turn) * long);
    pen.stroke();
  }
}

/// Every man and house round a battle, between the note `now` and the one after it.
export function field(now, next, houses, part, to) {
  const { tile, size, colours, n } = to;
  for (const house of houses) home(house, to);
  const later = new Map((next?.units ?? []).map((unit) => [unit[0], unit]));
  const men = now.units.map((unit) => {
    const [id, realm, x, y, sort, count, fights] = unit;
    const then = later.get(id);
    const mix = (a, b) => (a + (b - a) * part) / 10;
    return {
      id,
      realm,
      at: tile(mix(x, then?.[2] ?? x), mix(y, then?.[3] ?? y)),
      sort,
      count,
      fights: fights || then?.[6],
      // Who is not in the next note has fallen, or left the field.
      gone: next && !then ? part : 0,
    };
  });
  men.sort((a, b) => a.at[1] - b.at[1]);
  for (const one of men) {
    const [x, y] = one.at;
    // One of a file of many men is drawn a little larger.
    const large = size * [0.42, 0.62, 0.8, 1.1, 0.3][one.sort];
    const radius = Math.max(1.6, large * Math.min(1.8, one.count ** 0.25));
    pen.save();
    pen.globalAlpha *= 1 - one.gone;
    pen.beginPath();
    pen.ellipse(x, y + radius * 0.8, radius, radius * 0.4, 0, 0, 7);
    pen.fillStyle = "rgba(0,0,0,.35)";
    pen.fill();
    pen.beginPath();
    if (one.sort === 1)
      pen.ellipse(x, y, radius * 1.15, radius * 0.75, 0, 0, 7);
    else if (one.sort >= 2 && one.sort <= 3)
      pen.roundRect(
        x - radius,
        y - radius * 0.5,
        radius * 2,
        radius,
        radius / 3,
      );
    else pen.arc(x, y, radius, 0, 7);
    pen.fillStyle = css(light(colours[one.realm]), one.sort === 4 ? 0.7 : 1);
    pen.fill();
    pen.lineWidth = 1;
    pen.strokeStyle = "rgba(0,0,0,.8)";
    pen.stroke();
    pen.restore();
    if (one.fights && (n + one.id * 5) % 14 < 4)
      spark(one.id + n, x, y, radius);
  }
}

/// A short stroke of light beside a man who fights.
function spark(seed, x, y, radius) {
  const turn = chance(seed) * 7;
  const [a, b] = [Math.cos(turn), Math.sin(turn)];
  pen.lineWidth = 1.8;
  pen.strokeStyle = "rgba(255,240,170,.95)";
  pen.beginPath();
  pen.moveTo(x + a * radius, y + b * radius);
  pen.lineTo(x + a * radius * 2.4, y + b * radius * 2.4);
  pen.stroke();
}

/// A house as a plain block in its realm's colour.
function home([x, y, width, height, realm], { tile, size, colours }) {
  const colour = light(colours[realm]);
  const shade = (part) => css(colour.map((value) => Math.round(value * part)));
  const high = size * Math.min(1.6, 0.4 + 0.35 * Math.min(width, height));
  const [north, east, south, west] = [
    tile(x, y),
    tile(x + width, y),
    tile(x + width, y + height),
    tile(x, y + height),
  ];
  const up = ([a, b]) => [a, b - high];
  const face = (corners, fill) => {
    pen.beginPath();
    for (const corner of corners) pen.lineTo(...corner);
    pen.closePath();
    pen.fillStyle = fill;
    pen.fill();
    pen.lineWidth = 0.8;
    pen.strokeStyle = "rgba(0,0,0,.55)";
    pen.stroke();
  };
  face([west, south, up(south), up(west)], shade(0.5));
  face([south, east, up(east), up(south)], shade(0.35));
  face([north, east, south, west].map(up), shade(0.75));
}
