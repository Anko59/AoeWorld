import assert from "node:assert/strict";
import test from "node:test";
import { between, camera, empty, find, lay, parts, pictures } from "./cut.js";
import { plan } from "./plan.js";

const head = {
  name: "Testland",
  day: "1 May 2026",
  columns: 40,
  names: ["Ash", "Birch", "Cedar"],
};
/// Realm 1 overtakes realm 0 in the middle; realm 2 is gone from there on.
const notes = Array.from({ length: 217 }, (_, n) => ({
  tick: (n + 1) * 1_000,
  realms: [
    [0, 100, 10, 1_000],
    [1, 50 + n, 10, 10 * n],
    ...(n < 100 ? [[2, 5, 1, 50]] : []),
  ],
  land: [],
  men: [],
  fights: [],
}));
const homes = [
  [0, 10, 20],
  [1, 300, 310],
];
const hour = (tick) => ({
  tick,
  clock: tick,
  size: 0,
  tiles: 640,
  sides: [],
  at: [8, 8],
  homes,
  folder: `${tick}-0-0`,
});
const fight = (tick, size) => ({
  ...hour(tick),
  size,
  at: [100, 120],
  sides: [
    [0, 1_300],
    [1, size],
  ],
  folder: `${tick}-9-${size}`,
});
const hours = [1_200, 36_000, 72_000, 108_000, 144_000, 180_000, 215_900].map(
  hour,
);

test("the film has the start, the largest battles, the winner's rise and the end, in time order", () => {
  const film = plan({ head, notes }, [
    ...hours,
    fight(50_000, 40),
    fight(52_000, 90),
    fight(90_000, 30),
    fight(150_000, 60),
    fight(200_000, 20),
  ]);
  const kinds = film.scenes.map(({ kind }) => kind);
  assert.equal(kinds.length, 7);
  assert.equal(kinds[0], "start");
  assert.equal(kinds.at(-1), "end");
  const battles = film.scenes.filter(({ kind }) => kind === "battle");
  // 50,000 is the same war as 52,000, seen earlier and smaller.
  assert.deepEqual(
    battles.map(({ folder }) => folder),
    ["52000-9-90", "90000-9-30", "150000-9-60"],
  );
  assert.equal(
    battles[0].say,
    "1:26 h: Ash and Birch are at war: 1,300 men against 90.",
  );
  assert.deepEqual([film.scenes[0].x, film.scenes[0].y], [300, 310]);
  assert.match(
    film.scenes[0].say,
    /^0:02 h: 3 realms start .* This is Birch\.$/,
  );
  assert.ok(film.scenes.every(({ clock }) => clock));
});

test("the winner's place among the realms is told as it was then", () => {
  const { scenes } = plan({ head, notes }, hours);
  const rises = scenes
    .filter(({ kind }) => kind === "rise")
    .map(({ say }) => say);
  assert.equal(rises.length, 5);
  assert.match(rises[0], /Birch is number 2 of 3 realms, with 85 people\.$/);
  assert.match(rises.at(-1), /Birch is the strongest of 2 realms/);
});

test("a night without a battle, or cut short, still has its scenes", () => {
  const film = plan({ head, notes: notes.slice(0, 40) }, hours.slice(0, 2));
  assert.deepEqual(
    film.scenes.map(({ kind }) => kind),
    ["start", "end"],
  );
});

test("the parts of the film follow each other without a gap", () => {
  const ground = [{ at: 0 }, { at: 4 }, { at: 8 }];
  const all = parts([{ ground }, { ground }]);
  assert.equal(pictures(all), 25 * (4 + 2 * (2 + 1.8 + 8) + 3));
  assert.equal(find(all, 0).part.kind, "title");
  assert.deepEqual(find(all, 25 * 5), { part: all[1], t: 1 });
  assert.equal(find(all, pictures(all) - 1).part, all.at(-1));
  assert.deepEqual(between(ground, 5), { a: 1, b: 2, on: 0.25 });
  assert.deepEqual(between(ground, 10), { a: 1, b: 2, on: 1 });
});

test("the way down begins on the whole map and ends on the place", () => {
  const views = [
    { x: 320, y: 320, zoom: 0.01 },
    { x: 100, y: 120, zoom: 0.75 },
  ];
  assert.deepEqual(camera(views, 0), views[0]);
  const end = camera(views, 1);
  assert.deepEqual([end.x, end.y], [100, 120]);
  assert.ok(Math.abs(end.zoom - 0.75) < 1e-9);
  assert.deepEqual(lay(views[1], views[1]), { scale: 1, x: 0, y: 0 });
  // Ten tiles along x lie to the right and below, on the ground's diamond.
  const east = lay({ x: 110, y: 120, zoom: 0.5 }, views[1]);
  assert.deepEqual(east, { scale: 1.5, x: 480, y: 240 });
});

test("a black or plain picture is empty, a picture of the ground is not", () => {
  const of = (light) =>
    Uint8ClampedArray.from({ length: 4_000 }, (_, i) => light(i >> 2));
  assert.ok(empty(of(() => 0)));
  assert.ok(empty(of(() => 120)));
  assert.ok(!empty(of((n) => 80 + (n % 7) * 9)));
});
