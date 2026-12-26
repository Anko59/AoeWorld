// What the film of the nightly game tells, from its notes alone: who matters,
// and one sentence at a time. Every sentence is a fact of the notes.
export const TICKS_A_MINUTE = 600;
/// Before this minute the order of the realms is noise.
const SETTLED = 20;
/// A lead shorter than this, in minutes, is not told.
const LASTS = 10;
const CAST = 5;

export const clock = (tick) => {
  const minutes = Math.floor(tick / TICKS_A_MINUTE);
  return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}`;
};

/// The notes of one game: the first line says what is played, the others are
/// notes in time order. The last line of a game that was killed may be torn.
export function read(text) {
  const lines = text.split("\n").filter((line) => line !== "");
  const head = JSON.parse(lines[0]);
  const notes = [];
  for (const [at, line] of lines.slice(1).entries()) {
    try {
      notes.push(JSON.parse(line));
    } catch (error) {
      if (at !== lines.length - 2) throw error;
    }
  }
  if (notes.length < 2) throw new Error("fewer than two notes make no film");
  return { head, notes };
}

/// Every realm's score at every note; 0 once it is gone.
function scores(notes) {
  const realms = new Map();
  for (const [at, note] of notes.entries()) {
    for (const [realm, , , score] of note.realms) {
      if (!realms.has(realm))
        realms.set(realm, new Array(notes.length).fill(0));
      realms.get(realm)[at] = score;
    }
  }
  return realms;
}

/// The strongest realm of every note, once the order means something; a short
/// lead belongs to the realm that led before it.
function leaders(notes, score) {
  const lead = notes.map((_, at) => {
    let best = null;
    for (const [realm, line] of score)
      if (best === null || line[at] > score.get(best)[at]) best = realm;
    return best;
  });
  const runs = [];
  for (const [at, realm] of lead.entries()) {
    if (notes[at].tick < SETTLED * TICKS_A_MINUTE) continue;
    if (runs.at(-1)?.realm === realm) runs.at(-1).to = at;
    else runs.push({ realm, from: at, to: at });
  }
  const told = [];
  for (const run of runs) {
    const long =
      notes[run.to].tick - notes[run.from].tick >= LASTS * TICKS_A_MINUTE;
    if (long && told.at(-1)?.realm !== run.realm) told.push(run);
  }
  return told;
}

/// The note with the most men fighting on one place (three by three squares).
function largestFight(notes, columns) {
  let largest = null;
  for (const [at, note] of notes.entries()) {
    const men = new Map(note.fights);
    for (const [cell] of note.fights) {
      let sum = 0;
      for (const dy of [-1, 0, 1])
        for (const dx of [-1, 0, 1]) {
          const x = (cell % columns) + dx;
          if (x >= 0 && x < columns)
            sum += men.get(cell + dy * columns + dx) ?? 0;
        }
      if (sum > (largest?.men ?? 0)) largest = { at, cell, men: sum };
    }
  }
  return largest;
}

export function story({ head, notes }) {
  const score = scores(notes);
  const name = (realm) => head.names[realm] ?? `Realm ${realm + 1}`;
  const last = notes.length - 1;
  const top = (realm) => Math.max(...score.get(realm));
  // A realm without a note any more has nobody and nothing left.
  const gone = new Map();
  for (const [realm, line] of score) {
    let end = last;
    while (end >= 0 && line[end] === 0) end--;
    if (end < last) gone.set(realm, end + 1);
  }
  const lead = leaders(notes, score);
  const by = (value) =>
    [...score.keys()].sort((a, b) => value(b) - value(a) || a - b);
  const first = by((realm) => score.get(realm)[last])[0];
  const fallen = by((realm) => top(realm) - score.get(realm)[last]).filter(
    (realm) => score.get(realm)[last] < top(realm) / 2,
  );
  const cast = [
    ...new Set([
      first,
      ...lead.map((run) => run.realm),
      ...fallen.slice(0, 2),
      ...by((realm) => score.get(realm)[last]),
    ]),
  ].slice(0, CAST);

  const all = score.size;
  const lines = [{ at: 0, text: `${all} realms start with one town each.` }];
  // Only of realms in the picture, and none twice in a row.
  const told = lead
    .filter((run) => cast.includes(run.realm))
    .filter((run, n, runs) => n === 0 || runs[n - 1].realm !== run.realm);
  for (const [n, run] of told.entries())
    lines.push({
      at: run.from,
      text:
        n === 0
          ? `${name(run.realm)} is the strongest.`
          : `${name(run.realm)} takes the lead.`,
    });
  for (const realm of cast)
    if (gone.has(realm))
      lines.push({ at: gone.get(realm), text: `${name(realm)} is no more.` });
  const fight = largestFight(notes, head.columns);
  if (fight && fight.men >= 40)
    lines.push({
      at: fight.at,
      text: `The largest fight of the game: ${fight.men} men.`,
      fight: fight.cell,
    });
  lines.sort((a, b) => a.at - b.at);
  const stand = all - gone.size;
  const people = notes[last].realms.reduce((sum, realm) => sum + realm[1], 0);
  return {
    first,
    cast,
    gone,
    score,
    name,
    lines,
    title: head.name,
    under: `The game of ${head.day}: ${all} computer players, ${clock(notes[last].tick)} hours of play`,
    close: `${name(first)} is the strongest. ${stand} of ${all} realms still stand, with ${people.toLocaleString("en")} people.`,
  };
}

/// The sentence shown at a note: the newest one, but each stays long enough to
/// be read before the next one takes its place.
export function schedule(lines, notes, shown) {
  const out = [];
  for (const line of lines) {
    const from = Math.max(line.at, out.length ? out.at(-1).from + shown : 0);
    if (from < notes) out.push({ ...line, from });
  }
  return out;
}
