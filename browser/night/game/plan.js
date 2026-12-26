// What the film of the night shows (docs/scale/nightly-film.md): a few kept moments of the game in
// time order, where to look in each, and one sentence of it. Every sentence is a fact of the notes.
import { clock, story } from "../story.js";

/// Scenes at most, battles among them, and the least time between two scenes: ten minutes, less in
/// a short game.
const SCENES = 7;
const BATTLES = 3;
const APART = 6_000;

/// The realms at `tick`, the strongest first: [realm, people, soldiers, score].
function order(notes, tick) {
  const note = notes.findLast((one) => one.tick <= tick) ?? notes[0];
  return note.realms.toSorted((a, b) => b[3] - a[3] || a[0] - b[0]);
}

function battle(moment, name) {
  const [[a, men], [b, others]] = moment.sides;
  const more = (n) => n.toLocaleString("en");
  return `${name(a)} and ${name(b)} are at war: ${more(men)} men against ${more(others)}.`;
}

/// What is said of `realm`, seen at its home.
function rise(realm, name, realms) {
  const place = realms.findIndex(([one]) => one === realm);
  const people = realms[place][1].toLocaleString("en");
  if (place === 0)
    return `${name(realm)} is the strongest of ${realms.length} realms, with ${people} people.`;
  return `${name(realm)} is number ${place + 1} of ${realms.length} realms, with ${people} people.`;
}

/// `moments` are the `about.json` of the kept saves, each with its `folder`.
export function plan({ head, notes }, moments) {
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
    .filter((one) => one.size && one.sides.length > 1)
    .toSorted((a, b) => b.size - a.size || a.tick - b.tick);
  for (const one of battles)
    if (chosen.filter(({ kind }) => kind === "battle").length < BATTLES)
      if (free(one)) take(one, "battle");
  // Then the winner on its way up, always in the longest time nothing is shown of.
  while (chosen.length < SCENES) {
    const gap = (moment) =>
      Math.min(...chosen.map((one) => Math.abs(one.tick - moment.tick)));
    const next = hours.filter(free).toSorted((a, b) => gap(b) - gap(a))[0];
    if (!next) break;
    take(next, "rise");
  }
  chosen.sort((a, b) => a.tick - b.tick);
  const scenes = chosen.map((one) => {
    const realms = order(notes, one.tick);
    const [x, y] = one.kind === "battle" ? one.at : home(one).slice(1);
    const say =
      one.kind === "battle"
        ? battle(one, name)
        : one.kind === "start"
          ? `${told.score.size} realms start with one town each. This is ${name(first)}.`
          : one.kind === "end"
            ? told.close
            : rise(first, name, realms);
    return {
      folder: one.folder,
      kind: one.kind,
      tiles: one.tiles,
      // A game that went on in another job counts its own clock from there.
      clock: one.clock === one.tick,
      x,
      y,
      say: `${clock(one.tick)} h: ${say}`,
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
