// What the film of the night shows (docs/scale/nightly-film.md): a few kept moments of the game in
// time order, where to look in each, and one sentence of it. Every sentence is a fact of the notes.
import { clock, story, TICKS_A_MINUTE } from "../story.js";

/// Scenes at most, battles among them, and the least time between two scenes: ten minutes, less in
/// a short game.
const SCENES = 7;
const BATTLES = 3;
const APART = 6_000;
/// A film with fewer scenes is none.
export const LEAST = 3;

/// The realms at `tick`, the strongest first: [realm, people, soldiers, score].
function order(notes, tick) {
  const note = notes.findLast((one) => one.tick <= tick) ?? notes[0];
  return note.realms.toSorted((a, b) => b[3] - a[3] || a[0] - b[0]);
}

/// The sentence of a scene. That of a battle counts the `men` who fight in the picture, and its time is
/// `later` ticks after the kept moment.
export function said(scene, men = [], later = 0) {
  const time = `${clock(scene.tick + later)} h: `;
  if (scene.kind !== "battle") return time + scene.say;
  const [a, b] = men.map((count) => count.toLocaleString("en"));
  const [one, other] = scene.names;
  return `${time}${one} and ${other} fight here, ${a} men against ${b}.`;
}

/// What is said of `realm`, seen at its home.
function rise(realm, name, realms) {
  const place = realms.findIndex(([one]) => one === realm);
  const people = realms[place][1].toLocaleString("en");
  if (place === 0)
    return `${name(realm)} is the strongest of ${realms.length} realms, with ${people} people.`;
  return `${name(realm)} is number ${place + 1} of ${realms.length} realms, with ${people} people.`;
}

/// `moments` are the `about.json` of the kept saves, each with its `folder`. Those whose folder is in
/// `failed` could not be filmed: another battle or hour is taken for them.
export function plan({ head, notes }, moments, failed = new Set()) {
  const told = story({ head, notes });
  const { first, name } = told;
  const chosen = [];
  const ticks = moments.map(({ tick }) => tick);
  const apart = Math.min(APART, (Math.max(...ticks) - Math.min(...ticks)) / 10);
  const free = (moment) =>
    chosen.every((one) => Math.abs(one.tick - moment.tick) >= apart);
  const home = (moment) => moment.homes.find(([realm]) => realm === first);
  const hours = moments.filter((one) => !one.size && home(one));
  const take = (moment, kind) => chosen.push({ ...moment, kind });
  if (hours.length) take(hours[0], "start");
  if (hours.length > 1) take(hours.at(-1), "end");
  const battles = moments
    .filter((one) => one.sides.length > 1 && !failed.has(one.folder))
    .toSorted((a, b) => b.sides[1][1] - a.sides[1][1] || a.tick - b.tick);
  for (const one of battles)
    if (chosen.filter(({ kind }) => kind === "battle").length < BATTLES)
      if (free(one)) take(one, "battle");
  // Then the winner on its way up, always in the longest time nothing is shown of.
  while (chosen.length < SCENES) {
    const gap = (moment) =>
      Math.min(...chosen.map((one) => Math.abs(one.tick - moment.tick)));
    const next = hours
      .filter((one) => free(one) && !failed.has(one.folder))
      .toSorted((a, b) => gap(b) - gap(a))[0];
    if (!next) break;
    take(next, "rise");
  }
  chosen.sort((a, b) => a.tick - b.tick);
  const filmed = chosen.filter((one) => !failed.has(one.folder));
  const scenes = filmed.map((one) => {
    const realms = order(notes, one.tick);
    const [x, y] = one.kind === "battle" ? one.at : home(one).slice(1);
    const fighting = one.sides.map(([realm]) => realm);
    const say = {
      start: `${told.score.size} realms start with one town each. This is ${name(first)}.`,
      end: told.close,
      rise: rise(first, name, realms),
    }[one.kind];
    return {
      folder: one.folder,
      kind: one.kind,
      tick: one.tick,
      tiles: one.tiles,
      // A game that went on in another job counts its own clock from there.
      clock: one.clock === one.tick,
      x,
      y,
      // The realm whose age, people and stores the bar at the top shows.
      shown: fighting[0] ?? first,
      realms: fighting,
      names: fighting.map(name),
      say,
    };
  });
  return {
    name: told.title,
    day: head.day,
    title: told.title,
    under: told.under,
    scenes,
  };
}

/// What is filmed first when the time may run out: the start, the end, the battles, then the rest.
const FIRST = ["start", "end", "battle", "map", "rise"];

/// The scene to film next, or none when all are `made`.
export function next(scenes, made) {
  return scenes
    .filter(({ folder }) => !made.has(folder))
    .toSorted((a, b) => FIRST.indexOf(a.kind) - FIRST.indexOf(b.kind))[0];
}

/// Keep the same whole-world camera on every hour, including the hours
/// either side of a battle. The first save is two minutes into the game.
export function timeline(input, moments, failed = new Set()) {
  const film = plan(input, moments, failed);
  const { first, name } = story(input);
  const hours = moments.filter((one) => !one.size && !failed.has(one.folder));
  const selected = film.scenes.filter(({ kind }) => kind !== "rise");
  for (const one of hours) {
    if (selected.some(({ folder }) => folder === one.folder)) continue;
    // The penultimate note and the exact hour can both be kept.
    // Show the final result once, at its own time.
    if (
      selected.some(
        (end) =>
          end.kind === "end" &&
          end.tick >= one.tick &&
          end.tick - one.tick < TICKS_A_MINUTE,
      )
    )
      continue;
    const realms = order(input.notes, one.tick);
    if (!realms.length) continue;
    const leader = realms[0][0];
    const [x, y] = one.homes.find(([id]) => id === first)?.slice(1) ?? one.at;
    selected.push({
      ...one,
      x,
      y,
      kind: "map",
      realms: [],
      say: rise(leader, name, realms),
    });
  }
  selected.sort((a, b) => a.tick - b.tick);
  return { ...film, scenes: selected };
}

export function newPlace(at, filmed) {
  return filmed.every(
    (before) => Math.hypot(at.x - before.x, at.y - before.y) >= 48,
  );
}
