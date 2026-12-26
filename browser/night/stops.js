// Where the camera of the night film goes: the largest battle, how the winner rose and how others
// fell. The choice follows the films of the tournament: few stops, well apart, each at a fight.
import { SETTLED, TICKS_A_MINUTE } from "./story.js";

/// Stops of one film.
const STOPS = 6;
/// The whole map is never shown for more than this part of the game: before, the camera goes to the
/// ground of a realm, also when nobody fights there.
const LONG = 0.22;
/// Fewer men on the second side make no battle worth a stop.
const FEWEST = 12;
/// Notes looked through round the moment a realm rises, and in which one falls.
const ROUND = 36;
const FALL = 60;

/// The nine squares round a place of the map.
export function around(cell, columns) {
  const cells = [];
  for (const dy of [-1, 0, 1])
    for (const dx of [-1, 0, 1]) {
      const x = (cell % columns) + dx;
      const y = Math.floor(cell / columns) + dy;
      if (x >= 0 && x < columns && y >= 0 && y < columns)
        cells.push(y * columns + x);
    }
  return cells;
}

/// The soldiers of each realm round a place, the most first.
export function sides(note, cell, columns) {
  const near = new Set(around(cell, columns));
  const men = new Map();
  for (const [at, realm, count] of note.men)
    if (near.has(at)) men.set(realm, (men.get(realm) ?? 0) + count);
  return [...men].sort((a, b) => b[1] - a[1] || a[0] - b[0]);
}

/// Every place where men fight, with who stands there. A battle counts by its
/// second side: many against few is no battle.
export function battles(notes, columns) {
  const all = [];
  for (const [at, note] of notes.entries())
    for (const [cell, men] of note.fights) {
      if (men < 6) continue;
      const who = sides(note, cell, columns);
      if ((who[1]?.[1] ?? 0) >= FEWEST)
        all.push({ at, cell, sides: who, size: who[1][1] });
    }
  return all;
}

/// What the game noted of a place from near; none when it did not watch there.
export function close(note, cell, columns) {
  const far = (one) =>
    Math.max(
      Math.abs((one.square % columns) - (cell % columns)),
      Math.abs(Math.floor(one.square / columns) - Math.floor(cell / columns)),
    );
  return (note?.near ?? []).find((one) => far(one) <= 2) ?? null;
}

/// The middle of a realm's ground at a note, and how many squares it reaches.
export function ground(notes, at, realm, columns) {
  const held = new Set();
  for (const note of notes.slice(0, at + 1)) {
    if (note.whole) held.clear();
    for (const [cell, owner] of note.land)
      if (owner === realm) held.add(cell);
      else held.delete(cell);
  }
  if (!held.size) return null;
  const xs = [...held].map((cell) => cell % columns).sort((a, b) => a - b);
  const ys = [...held]
    .map((cell) => Math.floor(cell / columns))
    .sort((a, b) => a - b);
  const part = (line, of) => line[Math.floor((line.length - 1) * of)];
  const reach = Math.max(
    part(xs, 0.9) - part(xs, 0.1),
    part(ys, 0.9) - part(ys, 0.1),
  );
  return { cell: part(ys, 0.5) * columns + part(xs, 0.5), reach };
}

const percent = (share) =>
  share < 0.1
    ? `${Math.round(share * 1000) / 10} %`
    : `${Math.round(share * 100)} %`;

/// The stops of the film in time order. `apart` is the fewest notes between two.
export function stops({ head, notes }, told, apart) {
  const { columns } = head;
  const { score, first, name } = told;
  const last = notes.length - 1;
  const all = battles(notes, columns);
  const total = notes.map((_, at) =>
    [...score.values()].reduce((sum, line) => sum + line[at], 0),
  );
  const share = (realm, at) => score.get(realm)[at] / Math.max(1, total[at]);
  const best = (from, to, value) => {
    let top = null;
    for (const fight of all) {
      if (fight.at < from || fight.at > to) continue;
      const worth = value(fight);
      if (worth > (top?.worth ?? 0)) top = { ...fight, worth };
    }
    return top;
  };
  const men = (realm) => (fight) => {
    const own = fight.sides.find((side) => side[0] === realm)?.[1] ?? 0;
    const other = fight.sides.find((side) => side[0] !== realm)?.[1] ?? 0;
    return Math.min(own, other);
  };
  const out = [];
  /// The most important come first; a later one too near to them is left out.
  const quiet = [];
  const add = (stop) => {
    if (stop && !stop.battle && !quiet.includes(stop)) return quiet.push(stop);
    if (!stop || out.length >= STOPS || stop.at < 1) return;
    if (out.every((other) => Math.abs(other.at - stop.at) >= apart))
      out.push(stop);
  };
  /// A place without a battle shows the realm's own ground.
  const place = (realm, at, fight) => {
    if (fight) {
      const { at, cell, sides } = fight;
      return { at, cell, sides, realm, battle: true };
    }
    const own = ground(notes, at, realm, columns);
    return own && { at, cell: own.cell, reach: own.reach, realm };
  };

  const largest = best(0, last, (fight) => fight.size);
  if (largest) {
    const sum = largest.sides.reduce((men, side) => men + side[1], 0);
    add({
      at: largest.at,
      cell: largest.cell,
      sides: largest.sides,
      battle: true,
      largest: true,
      text: `The largest battle of the game: ${sum.toLocaleString("en")} men.`,
    });
  }

  const settled = notes.findIndex(
    (note) => note.tick >= SETTLED * TICKS_A_MINUTE,
  );
  if (settled >= 0) {
    // The rise: where the winner took the lead for good.
    const lead = told.leads.findLast((run) => run.realm === first);
    const from = lead?.from ?? settled;
    const rise = place(
      first,
      from,
      best(from - ROUND, from + ROUND, men(first)),
    );
    if (rise)
      add({
        ...rise,
        text:
          !lead || lead === told.leads[0]
            ? `${name(first)} is the strongest.`
            : `${name(first)} takes the lead.`,
      });

    // The falls: who had the most and lost it.
    const falls = [];
    for (const [realm, line] of score) {
      if (realm === first) continue;
      let high = settled;
      for (let at = settled; at <= last; at++)
        if (share(realm, at) > share(realm, high)) high = at;
      let low = high;
      for (let at = high; at <= last; at++) if (line[at] < line[low]) low = at;
      const lost = 1 - line[low] / Math.max(1, line[high]);
      if (lost < 0.5) continue;
      // The notes in which most of it went.
      let cut = high;
      const loss = (at) => line[at] - line[Math.min(low, at + FALL)];
      for (let at = high; at < low; at++) if (loss(at) >= loss(cut)) cut = at;
      const rank =
        1 +
        [...score.keys()].filter(
          (other) => share(other, high) > share(realm, high),
        ).length;
      falls.push({
        realm,
        high,
        low,
        cut,
        rank,
        drama: share(realm, high) * lost,
      });
    }
    falls.sort((a, b) => b.drama - a.drama || a.realm - b.realm);
    for (const { realm, high, low, cut, rank } of falls.slice(0, 6)) {
      const once =
        rank === 1
          ? "once the strongest"
          : `once number ${rank} of ${score.size}`;
      const stop = place(realm, cut, best(cut, cut + FALL, men(realm)));
      if (!stop) continue;
      const to = share(realm, low);
      add({
        ...stop,
        text: `${name(realm)}, ${once}, falls from ${percent(share(realm, high))} to ${to ? percent(to) : "nothing"}.`,
      });
    }
  }
  const pair = ([[one], [other]]) =>
    [one, other].sort((a, b) => a - b).join(" ");
  const wars = new Set(
    out.filter((stop) => stop.sides).map((stop) => pair(stop.sides)),
  );
  // The next largest battles, then the ground of realms where nothing is fought.
  for (const fight of all.sort((a, b) => b.size - a.size || a.at - b.at)) {
    if (out.length >= STOPS - 2) break;
    const [[one], [other]] = fight.sides;
    // Each war is shown once.
    const war = pair(fight.sides);
    if (wars.has(war)) continue;
    const before = out.length;
    add({
      at: fight.at,
      cell: fight.cell,
      battle: true,
      text: `${name(one)} and ${name(other)} are at war.`,
    });
    if (out.length > before) wars.add(war);
  }
  for (const stop of quiet)
    if (out.every((other) => Math.abs(other.at - stop.at) > last * LONG))
      add(stop);
  return out.sort((a, b) => a.at - b.at);
}
