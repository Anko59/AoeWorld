import assert from "node:assert/strict";
import test from "node:test";
import { clock, read, schedule, story } from "./story.js";

/// A game of three realms in ten-minute notes: the first falls, the second wins.
function game() {
  const score = [
    [50, 10, 20],
    [60, 20, 20],
    [90, 30, 20],
    [80, 60, 20],
    [40, 90, 20],
    [10, 95, 20],
    [0, 99, 20],
    [0, 99, 20],
  ];
  const head = {
    name: "Umbria",
    day: "25 December 2026",
    columns: 4,
    names: ["Ashford", "Oakwick"],
  };
  const notes = score.map((realms, at) => ({
    tick: at * 6000,
    realms: realms.flatMap((value, realm) =>
      value ? [[realm, value, 1, value]] : [],
    ),
    land: [],
    men: [],
    fights:
      at === 4
        ? [
            [5, 30],
            [6, 25],
            [15, 9],
          ]
        : [],
  }));
  return { head, notes };
}

test("the story tells who leads, who falls and the largest fight, in their order", () => {
  const told = story(game());
  assert.equal(told.first, 1);
  assert.deepEqual(told.cast, [1, 0, 2]);
  assert.deepEqual(
    told.lines.map((line) => line.text),
    [
      "3 realms start with one town each.",
      "Ashford is the strongest.",
      "Oakwick takes the lead.",
      "The largest fight of the game: 55 men.",
      "Ashford is no more.",
    ],
  );
  assert.equal(
    told.close,
    "Oakwick is the strongest. 2 of 3 realms still stand, with 119 people.",
  );
  assert.equal(told.name(2), "Realm 3");
});

test("a sentence waits until the one before it was read, and none is told after the end", () => {
  const lines = [{ at: 0 }, { at: 1 }, { at: 9 }, { at: 9 }];
  assert.deepEqual(
    schedule(lines, 12, 4).map((line) => line.from),
    [0, 4, 9],
  );
});

test("a torn last note is left out and a torn one in the middle is an error", () => {
  const note = JSON.stringify({ tick: 1 });
  assert.equal(read(`{}\n${note}\n${note}\n{"ti`).notes.length, 2);
  assert.throws(() => read(`{}\n${note}\n{"ti\n${note}\n`));
  assert.throws(() => read(`{}\n${note}\n`), /fewer than two/);
});

test("the clock shows hours and minutes of the game", () => {
  assert.equal(clock(600 * 65), "1:05");
});

test("sentences name only realms in the picture", () => {
  // Seven realms lead for twenty minutes each, and the picture shows five.
  const notes = Array.from({ length: 160 }, (_, minute) => ({
    tick: minute * 600,
    realms: Array.from({ length: 7 }, (_, realm) => [
      realm,
      10,
      5,
      Math.min(6, Math.floor(minute / 20)) === realm ? 500 : 400,
    ]),
    land: [],
    men: [],
    fights: [],
  }));
  const names = ["A", "B", "C", "D", "E", "F", "G"];
  const told = story({
    head: { name: "Umbria", day: "1 May", columns: 8, names },
    notes,
  });
  assert.equal(told.cast.length, 5);
  const leads = told.lines.filter((line) => /strongest|lead/.test(line.text));
  assert.ok(leads.length > 1);
  for (const { text } of leads)
    assert.ok(told.cast.some((realm) => text.startsWith(`${names[realm]} `)));
});
