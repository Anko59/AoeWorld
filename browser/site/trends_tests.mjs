// Every chapter of Game trends draws from a `statistics.json` of the publisher's shape. The page's
// modules run as they are, over the few parts of a browser they use. `AI_STATISTICS=<file>` draws
// a real published file instead of the made-up one.
/* global process, setImmediate */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

class Node {
  constructor(tag = "#text", text = "") {
    this.tag = tag;
    this.text = text;
    this.childNodes = [];
    this.attributes = {};
    this.classList = {
      add: (name) =>
        (this.attributes.class = `${this.attributes.class ?? ""} ${name}`),
    };
  }
  setAttribute(name, value) {
    this.attributes[name] = value;
  }
  addEventListener() {}
  append(...children) {
    for (const child of children)
      this.childNodes.push(
        child instanceof Node ? child : new Node("#text", child),
      );
  }
  replaceChildren(...children) {
    this.childNodes = [];
    this.append(...children);
  }
  get textContent() {
    return (
      this.text + this.childNodes.map((child) => child.textContent).join(" ")
    );
  }
}

const charts = [];
globalThis.Node = Node;
globalThis.document = {
  createElement: (tag) => new Node(tag),
  createElementNS: (_, tag) => new Node(tag),
  createTextNode: (text) => new Node("#text", text),
};
globalThis.location = { hostname: "localhost" };
globalThis.ResizeObserver = class {
  constructor(draw) {
    this.draw = draw;
  }
  observe(box) {
    for (const width of [1100, 340])
      charts.push(() => this.draw([{ contentRect: { width }, target: box }]));
  }
};

function made() {
  const day = () => ({
    games: 20,
    civ_games: 20,
    plain_games: 1,
    logs: 12,
    water_games: 4,
    water_logs: 3,
    realms: 400,
    alive: 200,
    lived: 20000,
    ends: { 60: [20, 180] },
    kills: 9000,
    won: 1,
    led: 1,
    led_of: 1,
    aged: [390, 300, 100],
    age_minutes: [5000, 8000, 4000],
    villagers: 9000,
    villager_realms: 400,
    fielded: { 0: 900, 1: 3000 },
    water_fielded: {},
    log_trained: { 0: 900, 1: 3000, 2: 4, 3: 40 },
    log_water_trained: { 3: 40 },
    log_killed_by: { 1: 500 },
    log_towns: 60,
    log_razed: 300,
    log_monks: 0,
    log_changed: 900,
    log_tasks: { Idle: 5, Farming: 40, Moving: 10 },
    log_gathers: { Food: 4, Wood: 3 },
    log_delivered: [10, 100, 80, 40, 10],
  });
  const minute = () => ({
    games: 20,
    realms: 400,
    alive: 300,
    logs: 12,
    units: { 0: 900, 1: 300 },
    log_trained: {},
    log_tasks: { Idle: 1, Farming: 9 },
    log_stock: [200, 900, 800, 500, 100, 700],
    log_delivered: [200, 100, 80, 40, 10],
  });
  const kind = (name, group, cost) => ({ name, group, own: false, cost });
  const seat = [
    [0, 40, 1, 400, 760, 380],
    [1, 40, 1, 380, 760, 380],
  ];
  return {
    days: ["2026-12-30", "2026-12-31"],
    kinds: [
      kind("Villager", "villager", 50),
      kind("Champion", "land", 80),
      kind("Steward", "manager", 0),
      kind("Fishing Ship", "ship", 75),
    ],
    by_day: [day(), day()],
    by_minute: Array.from({ length: 19 }, minute),
    civs: ["Britons", "Franks", "Goths"].map((name) => ({ name, days: seat })),
    ais: [{ name: "Made-up AI", days: [[0, 40, 900, 9]] }],
    places: [
      {
        name: "Hill",
        side: 100,
        water: ["0001", "0000", "0000", "1000"],
        games: 8,
        placed: 8,
        starts: [
          { at: [5, 5], days: seat },
          { at: [50, 50], days: seat },
        ],
      },
    ],
    balance: {
      games: 12,
      units: [
        {
          kind: 1,
          trained: 900,
          lost: 600,
          kills: 800,
          destroyed: 100,
          spent: 90,
        },
      ],
      square: [1],
      kills: [[500]],
    },
    managers: {
      games: 12,
      realms: 240,
      kinds: [
        {
          kind: 2,
          made: 250,
          lost: 30,
          lived: 900,
          had: 240,
          first: 0,
          trained: 10,
          trainers: 9,
          orders: { Move: 4 },
        },
      ],
    },
    first_research: { Loom: 200 },
    jump: {
      from: "2026-12-30T20:20:00Z",
      maps: 2,
      before: { games: 20, alive: 280, logs: 12, towns: 600 },
      same: { games: 20, alive: 270, logs: 12, towns: 1100 },
      new: { games: 40, alive: 320, logs: 12, towns: 1700 },
    },
    records: [
      {
        what: "Biggest army of one realm",
        value: 900,
        game: "g",
        day: 1,
        map: "Hill",
        civ: "Goths",
        ai: "Made-up AI",
      },
    ],
    versions: [
      { from: "2026-12-30T01:00:00Z", games: 20, alive: 200 },
      { from: "2026-12-31T01:00:00Z", games: 20, alive: 100 },
    ],
  };
}

const file = process.env.AI_STATISTICS;
const statistics = file ? JSON.parse(readFileSync(file, "utf8")) : made();
globalThis.fetch = async () => ({ ok: true, json: async () => statistics });

const { chaptersView } =
  await import("../../crates/harness/src/site/tournament/page/trends/chapters.js");

for (const id of [
  "civs",
  "units",
  "survival",
  "places",
  "war",
  "economy",
  "managers",
  "balance",
]) {
  test(`the ${id} chapter draws`, async () => {
    const context = { id, data: {}, redraw() {} };
    chaptersView(context);
    await new Promise((done) => setImmediate(done));
    const { title, nodes } = chaptersView(context);
    for (const draw of charts.splice(0)) draw();
    const page = nodes.map((node) => node.textContent).join(" ");
    assert.ok(title.includes("Game trends"));
    assert.ok(nodes.at(-1).textContent.length > 100, page);
    assert.doesNotMatch(page, /NaN|undefined|\[object|Infinity/);
  });
}

test("a file that cannot be loaded is not asked for again at once", async () => {
  let asked = 0;
  globalThis.fetch = async () => {
    asked += 1;
    return { ok: false, status: 404 };
  };
  const fresh =
    await import("../../crates/harness/src/site/tournament/page/trends/chapters.js?failed");
  const context = {
    id: "war",
    data: {},
    redraw: () => fresh.chaptersView(context),
  };
  fresh.chaptersView(context);
  await new Promise((done) => setImmediate(done));
  assert.equal(asked, 1);
});

test("survival draws when only one build of the game has played", async () => {
  const one = made();
  one.versions = one.versions.slice(-1);
  globalThis.fetch = async () => ({ ok: true, json: async () => one });
  const fresh =
    await import("../../crates/harness/src/site/tournament/page/trends/chapters.js?one");
  const context = { id: "survival", data: {}, redraw() {} };
  fresh.chaptersView(context);
  await new Promise((done) => setImmediate(done));
  assert.doesNotThrow(() => fresh.chaptersView(context));
});

test("places follow the chosen days and claim no edge without a middle", async () => {
  const one = made();
  one.places[0].starts = one.places[0].starts.slice(0, 1);
  one.places[0].placed = 99;
  globalThis.fetch = async () => ({ ok: true, json: async () => one });
  const fresh =
    await import("../../crates/harness/src/site/tournament/page/trends/chapters.js?places");
  const context = { id: "places", data: {}, redraw() {} };
  fresh.chaptersView(context);
  await new Promise((done) => setImmediate(done));
  const page = fresh
    .chaptersView(context)
    .nodes.map((node) => node.textContent)
    .join(" ");
  assert.match(page, /Where it is good to start/);
  assert.match(page, /4 games/);
  assert.doesNotMatch(page, /99 games/);
});

test("survival and war say how the new maps did", async () => {
  globalThis.fetch = async () => ({ ok: true, json: async () => made() });
  const fresh =
    await import("../../crates/harness/src/site/tournament/page/trends/chapters.js?maps");
  const context = { id: "survival", data: {}, redraw() {} };
  fresh.chaptersView(context);
  await new Promise((done) => setImmediate(done));
  for (const [id, words] of [
    ["survival", /on the new maps, 8\. Thin evidence: only 2 maps/],
    ["war", /142 on the new ones\. Thin evidence: only 2 maps/],
  ]) {
    const { nodes } = fresh.chaptersView({ ...context, id });
    assert.match(nodes.map((node) => node.textContent).join(" "), words);
  }
});
