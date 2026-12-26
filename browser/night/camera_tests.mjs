import assert from "node:assert/strict";
import test from "node:test";
import { APART, RATE, parts, pictures, sentences, view } from "./camera.js";
import { battles, ground, stops } from "./stops.js";
import { story } from "./story.js";

const COLUMNS = 40;
const HEAD = {
  name: "Umbria",
  day: "26 December 2026",
  columns: COLUMNS,
  names: ["Ashford", "Oakwick", "Elmstead"],
};

/// Five hours of three realms, a note a minute: Oakwick leads from the start,
/// Ashford passes it at 100 and breaks it in a battle at 180.
function game() {
  const notes = Array.from({ length: 300 }, (_, at) => ({
    tick: at * 600,
    whole: at === 0,
    realms: [
      [0, 10, 5, at < 100 ? 50 : 200],
      [1, 10, 5, at < 180 ? 100 : 10],
      [2, 10, 5, 40],
    ],
    land:
      at === 0
        ? [
            [82, 0],
            [83, 0],
            [500, 1],
          ]
        : [],
    men: [],
    fights: [],
  }));
  notes[180].fights = [[500, 90]];
  notes[180].men = [
    [500, 0, 60],
    [501, 1, 50],
  ];
  // Many against few: no battle, though more men fight.
  notes[250].fights = [[700, 400]];
  notes[250].men = [
    [700, 0, 400],
    [700, 1, 3],
  ];
  return { head: HEAD, notes };
}

test("a battle counts by its second side", () => {
  const all = battles(game().notes, COLUMNS);
  assert.deepEqual(
    all.map(({ at, cell, size }) => [at, cell, size]),
    [[180, 500, 50]],
  );
});

test("the camera goes to the rise of the winner and to the largest battle", () => {
  const played = game();
  const all = stops(played, story(played), APART);
  assert.deepEqual(
    all.map(({ at, cell, text }) => [at, cell, text]),
    [
      [100, 82, "Ashford takes the lead."],
      [180, 500, "The largest battle of the game: 110 men."],
    ],
  );
});

test("a fall tells what the realm had and what it kept", () => {
  const played = game();
  for (const note of played.notes) note.fights = [];
  const fall = stops(played, story(played), APART).find(
    (stop) => stop.realm === 1,
  );
  assert.equal(
    fall.text,
    "Oakwick, once the strongest, falls from 53 % to 4 %.",
  );
});

test("a realm's ground is what it still holds", () => {
  const notes = [
    {
      whole: true,
      land: [
        [5, 0],
        [6, 0],
        [7, 1],
      ],
    },
    { whole: false, land: [[5, 1]] },
  ];
  assert.deepEqual(ground(notes, 1, 0, COLUMNS), { cell: 6, reach: 0 });
  assert.equal(ground(notes, 1, 2, COLUMNS), null);
});

test("the film shows every note once, in order, and goes near at each stop", () => {
  const all = [{ at: 4 }, { at: 120 }, { at: 299 }];
  const film = pictures(all, 299);
  assert.equal(film[0].at, 0);
  for (const [n, picture] of film.entries()) {
    if (n) assert.ok(picture.at >= film[n - 1].at);
    assert.ok(picture.at <= 299 && picture.near >= 0 && picture.near <= 1);
  }
  for (const stop of all) {
    const near = film.filter((one) => one.stop === stop && one.near === 1);
    assert.ok(near.length > 6 * RATE);
    assert.ok(near.at(-1).at >= Math.min(stop.at, 290));
  }
  let from = 0;
  for (const part of parts(all, 299)) {
    assert.equal(part.from, from);
    from = part.to;
  }
  assert.equal(from, 299);
});

test("a game without a stop is a film of the whole map", () => {
  assert.ok(pictures([], 100).every((picture) => picture.near === 0));
  assert.deepEqual(view({ near: 0 }, [10, 20]), {
    x: 10,
    y: 20,
    zoom: 1,
    to: [10, 20],
  });
});

test("a sentence of the map is read whole, before the camera leaves", () => {
  const film = pictures([{ at: 150 }], 299);
  const told = sentences([{ at: 0 }, { at: 1 }, { at: 150 }], film, 4);
  assert.deepEqual(
    told.map((line) => line.at),
    [0, 1, 150],
  );
  assert.equal(told[1].from, told[0].to);
  for (const { from, to } of told) {
    assert.equal(to - from, 4 * RATE);
    assert.ok(film.slice(from, to).every((picture) => !picture.stop));
  }
  // The end leaves no time to read it.
  assert.deepEqual(sentences([{ at: 298 }], film, 4), []);
});
