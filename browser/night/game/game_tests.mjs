/* global URL */
import assert from "node:assert/strict";
import test from "node:test";
import {
  between,
  camera,
  empty,
  find,
  lay,
  looked,
  parts,
  pictures,
  inspect,
  inspectScenes,
} from "./cut.js";
import {
  AROUND,
  best,
  forest,
  inView,
  moved,
  seconds,
  steady,
} from "./fights.js";
import { busy, next, plan, said } from "./plan.js";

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
  // The two sides and the time, without treating attack orders as a headcount.
  assert.equal(said(battles[0], 600), "1:27 h: Ash and Birch fight here.");
  assert.deepEqual([film.scenes[0].x, film.scenes[0].y], [300, 310]);
  assert.match(
    said(film.scenes[0]),
    /^0:02 h: 3 realms start .* This is Birch\.$/,
  );
  // The bar at the top shows the winner, and in a battle the larger side.
  assert.deepEqual([film.scenes[0].shown, battles[0].shown], [1, 0]);
  assert.ok(film.scenes.every(({ clock }) => clock));
});

test("another battle takes the place of one that could not be filmed, and nothing that of the start", () => {
  const moments = [
    ...hours,
    fight(52_000, 90),
    fight(90_000, 30),
    fight(150_000, 60),
    fight(200_000, 20),
    // Realms at peace are no battle.
    { ...fight(120_000, 500), sides: [] },
  ];
  const failed = new Set(["1200-0-0", "52000-9-90"]);
  const { scenes } = plan({ head, notes }, moments, failed);
  assert.deepEqual(
    scenes.filter(({ kind }) => kind === "battle").map(({ tick }) => tick),
    [90_000, 150_000, 200_000],
  );
  assert.ok(scenes.every(({ kind }) => kind !== "start"));
  assert.ok(scenes.every(({ folder }) => !failed.has(folder)));
});

test("the largest fight by its smaller side is shown, rather in the open and never one that is over", () => {
  const one = (x, y, players) => ({ x, y, players });
  const place = { x: 100, y: 100 };
  const wide = one(110, 100, { 0: 400, 1: 6 });
  const even = one(90, 100, { 0: 40, 1: 30 });
  const over = one(100, 100, { 0: 400, 1: 4 });
  const far = one(300, 100, { 0: 90, 1: 90 });
  const others = one(100, 90, { 0: 80, 2: 80 });
  const all = [wide, over, far, others, even];
  const chosen = (trees, fights = all) =>
    best(fights, [0, 1], place, 72, trees)?.x;
  assert.equal(chosen(new Map()), 90);
  assert.equal(chosen(new Map(), [over, far, others]), undefined);
  // Forest on and before the even fight: the open one is better seen.
  const open = one(110, 100, { 0: 20, 1: 20 });
  const trees = forest(
    [
      [11, 12],
      [11, 13],
      [12, 12],
      [12, 13],
    ].flatMap(([x, y]) => [(x << 13) | (127 << 3) | 1, y << 3]),
  );
  assert.equal(trees.size, 4);
  assert.equal(chosen(trees, [even, open]), 110);
  assert.deepEqual(inView(all, [0, 1], even, 0.75, 1600, 900), [440, 34]);
});

test("the middle of a fight stays in view wherever the camera looks for its men", () => {
  const fight = { x: 100, y: 100, players: { 0: 9, 1: 7 } };
  for (const [dx, dy] of AROUND) {
    const at = { x: 100 + dx, y: 100 + dy };
    assert.deepEqual(inView([fight], [0, 1], at, 0.75, 1600, 900), [9, 7]);
  }
});

test("the part of a picture that moves is counted", () => {
  const grass = Array.from({ length: 400 }, () => 90);
  const man = grass.map((light, n) => (n < 16 ? light + 60 : light));
  const wind = grass.map((light) => light + 10);
  assert.equal(moved(grass, wind), 0);
  assert.equal(moved(grass, man), 0.04);
});

test("a pause of the machine is cut out, and the clock of the page is read", () => {
  assert.deepEqual(steady([10, 10.5, 30, 30.5], 0.25), [0, 0.125, 0.375, 0.5]);
  assert.equal(seconds("07:05"), 425);
  assert.equal(seconds("1:07:05"), 4_025);
});

test("the cut checks every exposure, including those between whole seconds", () => {
  const ground = Array.from({ length: 60 }, (_, n) => ({ file: `g${n}` }));
  assert.deepEqual(looked({ views: [{ name: "whole" }], ground }), [
    "whole.jpg",
    ...Array.from({ length: 60 }, (_, n) => "g" + n),
  ]);
});

test("a warning or missing land refuses the film even over colourful activity", () => {
  const width = 400;
  const height = 224;
  const pixels = new Uint8ClampedArray(width * height * 4);
  const fill = (dark) => {
    for (let n = 0; n < width * height; n++) {
      const land = dark && n % 3 === 0 ? [56, 62, 60] : [162, 153, 94];
      pixels.set(n % 7 ? land : [32, 90, 138], n * 4);
    }
  };
  fill(false);
  const frame = { width, height, data: pixels };
  const check = (map) =>
    inspect(frame, frame, map && { x: 320, y: 320, tiles: 640, zoom: 0.02 });
  assert.doesNotThrow(() => check(true));
  for (let y = 16; y < 21; y++)
    for (let x = 5; x < 138; x++)
      pixels.set([101, 30, 30], 4 * (y * width + x));
  assert.throws(() => check(false), /banner/);
  assert.throws(() => check(true), /banner/);
  fill(true);
  assert.ok(!empty(pixels));
  assert.throws(() => check(true), /dark map/);
  pixels.fill(0);
  assert.throws(() => check(false), /empty/);
});

test("approaches check only the land inside the world, even by a corner", async () => {
  const whole = { name: "whole", x: 320, y: 320, zoom: 0.02 };
  const corner = { name: "z1", x: 0, y: 0, zoom: 0.05 };
  const scene = { views: [whole, corner], ground: [] };
  const make = (kind) => {
    const data = new Uint8ClampedArray(128 * 64 * 4);
    for (let y = 0; y < 64; y++)
      for (let x = 0; x < 128; x++) {
        const outside = kind !== "whole" && y - 32 < Math.abs(x - 64) / 2;
        const light = outside ? 41 : (kind === "dark" ? 56 : 120) + (x % 16);
        data.set([light, light, light], 4 * (128 * y + x));
      }
    const middle = { width: 128, height: 64, data };
    return { top: middle, middle };
  };
  const read = (kind) => (_at, name) =>
    make(name === "whole.jpg" ? "whole" : kind);
  await inspectScenes([scene], read("land"));
  await assert.rejects(
    inspectScenes([scene], read("dark")),
    /dark map in scene 1, picture 2/,
  );
  await assert.rejects(
    inspectScenes([{ ...scene, views: [corner] }], read("land")),
    /missing map/,
  );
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

test("the start, the end and the battles are filmed before the rest", () => {
  const { scenes } = plan({ head, notes }, [...hours, fight(90_000, 30)]);
  const made = new Set();
  const kinds = [];
  for (let one; (one = next(scenes, made)); made.add(one.folder))
    kinds.push(one.kind);
  assert.equal(kinds.length, scenes.length);
  assert.deepEqual(kinds.slice(0, 4), ["start", "end", "battle", "rise"]);
});

test("a night without a battle, or cut short, still has its scenes", () => {
  const film = plan({ head, notes: notes.slice(0, 40) }, hours.slice(0, 2));
  assert.deepEqual(
    film.scenes.map(({ kind }) => kind),
    ["start", "end"],
  );
});

test("the ending needs the winner's workers and never freezes the last picture", () => {
  const end = { kind: "end", shown: 0, ground: [{ at: 0 }, { at: 5 }] };
  assert.ok(!busy(end, { workers: { 1: 20 } }));
  assert.ok(!busy(end, { workers: { 0: 2 } }));
  assert.ok(busy(end, { workers: { 0: 3 } }));
  assert.equal(parts([end]).at(-1).still, 0);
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

test("every hour stays in the cut and two views of one clash cannot return", async () => {
  const { timeline, newPlace } = await import("./plan.js");
  const { scenes } = timeline({ head, notes }, [...hours, fight(72100, 40)]);
  assert.deepEqual(
    scenes.filter((one) => one.kind !== "battle").map((one) => one.tick),
    hours.map((one) => one.tick),
  );
  assert.equal(newPlace({ x: 103, y: 120 }, [{ x: 100, y: 118 }]), false);
  assert.equal(newPlace({ x: 200, y: 120 }, [{ x: 100, y: 118 }]), true);
  const all = parts([{ ground: [] }, { ground: [{ at: 0 }, { at: 5 }] }]);
  assert.deepEqual(
    all.map((one) => one.kind),
    ["title", "map", "map", "down", "ground"],
  );
});

test("each exposure is a game instant and the next tick arrives only when due", async () => {
  const { samples } = await import("./step.js");
  const list = samples(10, 25, 5);
  assert.equal(list.length, 126);
  assert.deepEqual(
    list.slice(0, 6).map(({ steps }) => steps),
    [2, 2, 2, 3, 3, 4],
  );
  for (const [n, { at, steps }] of list.entries()) {
    assert.equal(at, n / 25);
    assert.ok(steps - 2 <= at * 10 + 1e-8 && at * 10 < steps - 1);
  }
  assert.deepEqual(list.at(-1), { at: 5, steps: 52 });
});

test("neither early paint nor a late stop can pass a whole-map exposure", async () => {
  const { ready } = await import("./looks.js");
  const { runInNewContext } = await import("node:vm");
  const map = {
    relief: "source-shaded",
    terrainDraws: "0",
    realmNames: "0",
    holdingRuns: "2",
  };
  const error = { hidden: true, dataset: {} };
  const scene = {
    connected: "true",
    viewPainted: "true",
    lod: "map",
    chunksFailed: "0",
    chunksPending: "0",
  };
  const nodes = {
    "#scene": { dataset: scene },
    "#strategic-scene": { dataset: map },
    "#game-error": error,
  };
  const check = (loading = false) =>
    runInNewContext(`(${ready})({whole:true, loading})`, {
      loading,
      document: { querySelector: (id) => nodes[id] },
      getComputedStyle: (node) => node,
    });
  assert.equal(check(), false);
  map.terrainDraws = "1";
  assert.equal(check(), false);
  map.realmNames = "12";
  assert.equal(check(), true);
  map.detailPreview = "true";
  assert.equal(check(), false);
  delete map.detailPreview;
  error.dataset.clientStop = "frame-timeout";
  assert.equal(check(), "stopped");
  assert.equal(check(true), false);
  delete error.dataset.clientStop;
  nodes["#game-frame-timeout"] = { opacity: "1" };
  assert.equal(check(), "stopped");
  assert.equal(check(true), false);
  nodes["#game-frame-timeout"].opacity = "0";
  assert.equal(check(true), true);
  error.dataset.clientStop = "panic";
  error.dataset.clientFatal = "true";
  assert.equal(check(true), "stopped");
});

test("a stopped exposure never waits for recovery or retries in place", async () => {
  const { capture } = await import("./looks.js");
  for (const [before, after] of [
    ["stopped", true],
    [true, "stopped"],
    [true, true],
  ]) {
    const checks = [before, after];
    let shots = 0;
    const page = {
      evaluate: (_, options) => {
        assert.ok(!options.loading);
        return checks.shift();
      },
      screenshot: () => ++shots,
    };
    assert.equal(
      await capture(page, false),
      before === true && after === true ? 1 : null,
    );
    assert.equal(shots, before === true ? 1 : 0);
  }
});

test("a delayed heartbeat may recover but a crash still stops the game", async () => {
  const { readFile } = await import("node:fs/promises");
  const { runInNewContext } = await import("node:vm");
  const script = await readFile(
    new URL("../../../web/health/client.js", import.meta.url),
    "utf8",
  );
  const local = {
    dataset: {},
    addEventListener() {},
    animate() {
      return {
        effect: { getTiming: () => ({}), updateTiming() {} },
        cancel() {},
      };
    },
    parentElement: { classList: { remove() {} } },
  };
  let beat;
  const window = { addEventListener() {} };
  const document = { getElementById: () => local, addEventListener() {} };
  const worker = {
    postMessage(data) {
      if (data) beat = data.beat;
    },
  };
  function Worker() {
    return worker;
  }
  runInNewContext(script.slice(script.indexOf("const messages")), {
    window,
    document,
    Worker,
    clearTimeout() {},
    reportStop() {},
    performance: { now: () => 123 },
  });
  const health = window.aoeClientHealth;
  const old = beat;
  health.frame();
  worker.onmessage({ data: old });
  assert.equal(local.dataset.clientStop, undefined);
  worker.onmessage({ data: beat });
  assert.equal(local.dataset.clientStop, "frame-timeout");
  assert.equal(health.frame(), true);
  assert.equal(local.dataset.clientStop, undefined);
  health.fail("panic");
  assert.equal(health.frame(), false);
  assert.equal(local.dataset.clientStop, "panic");
});

test("the 5:59 checkpoint gives way to the six hour result", async () => {
  const { timeline } = await import("./plan.js");
  const { scenes } = timeline({ head, notes }, [...hours, hour(216000)]);
  assert.deepEqual(
    scenes.map(({ tick }) => tick),
    [1200, 36000, 72000, 108000, 144000, 180000, 216000],
  );
  assert.equal(scenes.at(-1).kind, "end");
});

test("a scene's first picture shows all its land, or the middle of what matters on larger land", async () => {
  const { MOST_BYTES, NAMES, view } = await import("./scenes.js");
  const small = view("start", { x: 9, y: 9, size: [48, 24] });
  assert.deepEqual([small.x, small.y], [24, 12]);
  assert.ok(small.zoom * (48 + 24) * 64 <= 1280);
  const large = { x: 70, y: 90, size: [160, 160] };
  assert.deepEqual(view("start", large), { x: 70, y: 90, zoom: 0.1 });
  assert.ok(view("decision", large).zoom > view("way", large).zoom);
  // 35 scenes stay below 15 MB.
  assert.ok(35 * NAMES.length * MOST_BYTES < 15_000_000);
});
