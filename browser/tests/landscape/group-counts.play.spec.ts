import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";

// The contract of the far view: everything groups by nearness and zoom under
// one rule, every group says how much it stands for, and symbols never overlap.
const MINE = 0x4191f5;
const THEIRS = 0xe0302a;
const CENTRE = 4000;
type Symbol = {
  layer: string;
  lane: number;
  x: number;
  y: number;
  half: number;
  above: number;
  below: number;
  count: number;
};
type Board = {
  settlements(rows: number[]): void;
  resources(rows: number[]): void;
  forces(rows: number[]): void;
  provinceMap(hash: string): void;
  depleted(ids: number[], begin: boolean, complete: boolean): void;
  seats(rows: number[]): void;
  receive(...rows: number[][]): void;
  frame(state: number[]): boolean;
  entity(x: number, y: number): number;
  pick(x: number, y: number): number[] | null;
};
type Frame = { zoom: number; x?: number; y?: number };

const men = (
  x: number,
  y: number,
  count: number,
  owner = 1,
  tag = 32,
): number[] =>
  Array.from({ length: count }, () => [
    tag + (owner === 1 ? 8 : 0),
    x,
    y,
    owner,
    owner === 1 ? MINE : THEIRS,
  ]).flat();
const VILLAGER = 34;

// A Steward's Town Center (id, tile) as the client reports it.
const steward = (id: number, x: number, y: number) => [
  id,
  x,
  y,
  0,
  id + 5000,
  25,
  27,
  0,
];
const army = (id: number, x: number, y: number) => [
  id,
  x,
  y,
  1,
  0,
  42,
  0,
  0,
  NaN,
  NaN,
  20,
  10,
  6,
  4,
  2,
  4,
  MINE,
];

async function board(
  page: Page,
  world: {
    units?: number[];
    sites?: number[];
    nodes?: number[];
    seats?: number[];
    castles?: number[];
    armies?: number[];
  },
  menu = "",
) {
  await page.route("**/groups-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas>${menu}`,
    }),
  );
  await page.goto("/groups-test");
  await page.evaluate(async (world) => {
    const { initStrategic } = (await import(
      "/navigation/strategic.js" as string
    )) as { initStrategic(fog: object, actors: object): Board };
    const units = world.units ?? [];
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => units, revision: () => 1 },
    );
    strategic.settlements(world.sites ?? []);
    strategic.resources(world.nodes ?? []);
    strategic.seats(world.seats ?? []);
    strategic.receive(world.armies ?? [], world.castles ?? [], [], [], [], []);
    (window as unknown as { board: Board }).board = strategic;
  }, world);
  return ({ zoom, x = 4000, y = 4000 }: Frame) =>
    page.evaluate(
      ([zoom, x, y]) => {
        const { board } = window as unknown as { board: Board };
        board.frame([8000, 8000, x, y, 1280, 720, zoom, zoom < 1 / 32 ? 2 : 1]);
        const canvas =
          document.querySelector<HTMLCanvasElement>("#strategic-scene");
        return JSON.parse(canvas?.dataset.symbols ?? "[]") as Symbol[];
      },
      [zoom, x, y] as const,
    );
}

const of = (symbols: Symbol[], layer: string) =>
  symbols.filter((s) => s.layer === layer);
const sum = (symbols: Symbol[]) => symbols.reduce((n, s) => n + s.count, 0);
const overlaps = (symbols: Symbol[]) =>
  symbols.flatMap((a, i) =>
    symbols
      .slice(i + 1)
      .filter(
        (b) =>
          Math.abs(a.x - b.x) < a.half + b.half - 0.01 &&
          a.y - a.above < b.y + b.below - 0.01 &&
          b.y - b.above < a.y + a.below - 0.01,
      )
      .map((b) => [a, b]),
  );

// A kingdom around the centre, small enough to be in view at every zoom below.
const spread = (n: number, reach: number) =>
  Array.from({ length: n }, (_, i): [number, number] => [
    CENTRE + ((i * 7919) % (reach * 2)) - reach,
    CENTRE + ((i * 104729) % (reach * 2)) - reach,
  ]);

test("zooming out merges, zooming in splits, and every layer keeps its whole count", async ({
  page,
}) => {
  const at = spread(60, 90);
  const look = await board(page, {
    units: at.flatMap(([x, y], i) => [
      ...men(x, y, 10, 1 + (i % 2)),
      ...men(y, x, 5, 1, VILLAGER),
    ]),
    nodes: at.flatMap(([x, y], i) => [i % 2 ? 1 : 4, x, y, i * 2, 0]),
    castles: at.slice(0, 20).flatMap(([x, y], i) => steward(i + 1, x, y)),
  });
  const layers = ["armies", "workers", "resources", "managers"];
  const totals = [600, 300, 60, 20];
  let before = [0, 0, 0, 0];
  for (const zoom of [0.0025, 0.01, 0.045]) {
    const symbols = await look({ zoom });
    expect(
      layers.map((name) => sum(of(symbols, name))),
      `nothing is lost at ${zoom}`,
    ).toEqual(totals);
    const shown = layers.map((name) => of(symbols, name).length);
    shown.forEach((n, i) => {
      expect(n, `${layers[i]} at ${zoom}`).toBeGreaterThanOrEqual(
        before[i] ?? 0,
      );
    });
    expect(overlaps(symbols)).toEqual([]);
    before = shown;
  }
  // The whole kingdom is a hand span wide in the first view: one symbol per
  // kind and side. Close in, every layer has split.
  const wide = await look({ zoom: 0.0025 });
  expect(layers.map((name) => of(wide, name).length)).toEqual([2, 1, 2, 1]);
  expect(Math.min(...before)).toBeGreaterThan(2);
});

test("a crowded view never overlaps and holds still while the camera pans", async ({
  page,
}) => {
  const at = spread(400, 1200);
  const look = await board(page, {
    units: at.flatMap(([x, y], i) => [
      ...men(x, y, 6 + (i % 40), 1 + (i % 4)),
      ...men(y, x, 3, 1, VILLAGER),
    ]),
    nodes: at.flatMap(([x, y], i) => [i % 5, y, x, i * 2, 0]),
    sites: at.flatMap(([x, y], i) => [
      ...[i, x, y, x + 2, y + 2, 1, i % 3 ? THEIRS : MINE],
      ...[i % 3 ? 0 : 1, -1, 1 + (i % 3)],
    ]),
    castles: at.slice(0, 80).flatMap(([x, y], i) => steward(i + 1, x, y)),
  });
  const still = await look({ zoom: 0.01 });
  expect(still.length).toBeGreaterThan(20);
  expect(overlaps(still)).toEqual([]);
  // 20 tiles along x move everything 12.8 px left and 6.4 px up.
  const moved = await look({ zoom: 0.01, x: 4020 });
  const middle = still.filter(
    (s) => Math.abs(s.x - 640) < 500 && Math.abs(s.y - 360) < 250,
  );
  for (const symbol of middle) {
    expect(
      moved.some(
        (s) =>
          s.layer === symbol.layer &&
          s.count === symbol.count &&
          Math.abs(s.x - symbol.x + 12.8) < 0.01 &&
          Math.abs(s.y - symbol.y + 6.4) < 0.01,
      ),
      JSON.stringify(symbol),
    ).toBe(true);
  }
});

test("armies are drawn at the bottom of the screen, whether or not the menu covers them", async ({
  page,
}) => {
  const zoom = 0.02;
  // The tile whose place on screen is (640, y).
  const tile = (y: number) => CENTRE + (y - 360) / (64 * zoom);
  const look = await board(
    page,
    { units: [600, 660].flatMap((y) => men(tile(y), tile(y), 9)) },
    '<section id="bottom-panel" data-frame="native" style="position:fixed;left:0;right:0;bottom:0;height:202px"><div id="commands"></div><section id="selection" data-count="0"></section></section>',
  );
  const symbols = await look({ zoom });
  expect(of(symbols, "armies").map((s) => [s.x, Math.round(s.y)])).toEqual([
    [640, 630],
  ]);
  // The menu is measured a moment later; it moves nothing.
  await page.waitForTimeout(400);
  expect(await look({ zoom })).toEqual(symbols);
});

test("fish and food on one coast keep their own symbols and counts", async ({
  page,
}) => {
  // Tiles along a line, so every pair of neighbouring bins holds both kinds.
  const nodes = Array.from({ length: 120 }, (_, i) => i).flatMap((i) => [
    ...[4, CENTRE, CENTRE - 300 + 5 * i, i * 2, 0],
    ...[0, CENTRE, CENTRE - 298 + 5 * i, i * 2 + 1000, 0],
  ]);
  const look = await board(page, { nodes });
  for (const zoom of [0.0025, 0.005, 0.01]) {
    const shown = of(await look({ zoom }), "resources");
    for (const kind of [0, 4])
      expect(sum(shown.filter((s) => s.lane === kind))).toBe(120);
  }
});

test("in a dense town every symbol whose ground is in view is drawn whole", async ({
  page,
}) => {
  const zoom = 0.06;
  // Buildings over the whole screen and past its edges; one Steward every
  // 160 x 120 px of it, up to the borders.
  const grid = (n: number) =>
    Array.from({ length: n * n }, (_, i) => [i % n, Math.floor(i / n)]);
  const sites = grid(50).flatMap(([i = 0, j = 0], id) => {
    const [x, y] = [CENTRE - 250 + i * 10, CENTRE - 250 + j * 10];
    return [id, x, y, x + 4, y + 4, 1, MINE, 1, -1, 1];
  });
  const castles = grid(6).flatMap(([i = 0, j = 0], id) => {
    const u = (30 + i * 244 - 640) / (64 * zoom);
    const v = (30 + j * 132 - 360) / (32 * zoom);
    return steward(id + 1, CENTRE + (u + v) / 2, CENTRE + (v - u) / 2);
  });
  const look = await board(page, { sites, castles });
  const managers = of(await look({ zoom }), "managers");
  expect(sum(managers)).toBe(36);
  for (const { x, y, half, above, below } of managers) {
    expect(x - half).toBeGreaterThanOrEqual(0);
    expect(y - above).toBeGreaterThanOrEqual(0);
    expect(x + half).toBeLessThanOrEqual(1280);
    expect(y + below).toBeLessThanOrEqual(720);
  }
  expect(overlaps(managers)).toEqual([]);
});

test("a town carries its realm's name, except on the whole world where the land does", async ({
  page,
}) => {
  const sites = Array.from({ length: 100 }, (_, i) => i).flatMap((i) => {
    const [x, y] = [CENTRE + (i % 10) * 6, CENTRE + Math.floor(i / 10) * 6];
    return [i, x, y, x + 4, y + 4, 1, MINE, 1, -1, 1];
  });
  const look = await board(page, { sites });
  await page.evaluate((colour) => {
    window.dispatchEvent(
      new CustomEvent("aoe-seats", {
        detail: {
          viewer: 1,
          seats: new Map([[1, { colour, realm: "Avalon", stance: 2 }]]),
        },
      }),
    );
    const said: string[] = [];
    (window as unknown as { said: string[] }).said = said;
    const context = document
      .querySelector<HTMLCanvasElement>("#strategic-scene")
      ?.getContext("2d");
    if (!context) throw new Error("no far view");
    const fill = context.fillText.bind(context);
    context.fillText = (text, x, y) => {
      said.push(text);
      fill(text, x, y);
    };
  }, MINE);
  const named = async (zoom: number) => {
    await look({ zoom });
    return page.evaluate(() =>
      (window as unknown as { said: string[] }).said.splice(0),
    );
  };
  expect(await named(0.002)).not.toContain("Avalon");
  expect(await named(0.02)).toContain("Avalon");
});

test("an enemy army beyond the detailed stream shows as soon as your own does, and leaves with its report", async ({
  page,
}) => {
  const look = await board(page, { units: men(3800, 3800, 20) });
  const report = (rows: number[]) =>
    page.evaluate((rows) => {
      (window as unknown as { board: Board }).board.forces(rows);
    }, rows);
  // x, y, owner, colour, unit kind, men, civilian: soldiers and villagers.
  await report([
    ...[4200, 4200, 2, THEIRS, 2, 12, 0],
    ...[4203, 4200, 2, THEIRS, 1, 8, 0],
    ...[4200, 4200, 2, THEIRS, 0, 5, 1],
  ]);
  for (const zoom of [0.0016, 0.006, 0.02]) {
    const symbols = await look({ zoom });
    const armies = of(symbols, "armies");
    expect(armies.map((s) => s.count)).toEqual([20, 20]);
    expect(armies.map((s) => s.lane).sort()).toEqual([0, 2]);
    expect(sum(of(symbols, "workers"))).toBe(5);
    expect(overlaps(symbols)).toEqual([]);
  }
  await report([]);
  await expect
    .poll(async () => of(await look({ zoom: 0.02 }), "armies").length)
    .toBe(1);
});

test("the resource chart counts every node of the map, less the spent ones", async ({
  page,
}) => {
  // Two words for each place: kind, nodes and column, then the row.
  const row = (kind: number, count: number, x: number, y: number) => [
    (kind | (count << 3) | (x << 10)) >>> 0,
    y,
  ];
  const chart = Uint32Array.from([
    ...row(1, 40, 3804, 3804),
    ...row(1, 9, 4204, 4204),
    ...row(4, 1, 4100, 3900),
  ]);
  await page.route("**/maps/chart/resources", (route) =>
    route.fulfill({
      contentType: "application/octet-stream",
      body: Buffer.from(chart.buffer),
    }),
  );
  const look = await board(page, {});
  // One tree of the first stand is felled: tile 3801, 3802 as an id in halves.
  await page.evaluate(() => {
    const { board } = window as unknown as { board: Board };
    const id = (3802n << 19n) | (3801n << 1n);
    board.provinceMap("chart");
    board.depleted([Number(id & 0xffffffffn), Number(id >> 32n)], true, true);
  });
  const counts = async (zoom: number) => {
    const shown = of(await look({ zoom }), "resources");
    return [1, 4].map((kind) => sum(shown.filter((s) => s.lane === kind)));
  };
  await expect.poll(() => counts(0.02)).toEqual([48, 1]);
  expect(await counts(0.0025)).toEqual([48, 1]);
});

test("own men, allies and enemies never share a symbol, and one group wears one unit icon", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(
    async (records) => {
      const { countUnits, leadShare, unitRule } = await import(
        "/navigation/landscape/groups.js" as string
      );
      const { groupItems, OWN, OTHER, FOE } = await import(
        "/navigation/landscape/layout/group.js" as string
      );
      const side = (owner: number, own: boolean) =>
        own ? OWN : owner === 4 ? OTHER : FOE;
      const cells = countUnits(records, side);
      return groupItems(cells, 96, 1, unitRule)
        .map(
          (group: {
            side: number;
            count: number;
            shares: { owner: number; count: number }[];
          }) => [
            group.side,
            group.count,
            group.shares.map((s) => s.owner).sort(),
            leadShare(group).owner,
            leadShare(group).kind,
          ],
        )
        .sort((a: number[], b: number[]) => (a[0] ?? 0) - (b[0] ?? 0));
    },
    [
      // Yours: 4 of kind 2, 3 of kind 1 in one cell, 2 more of kind 1 beside it.
      ...men(10, 10, 4, 1, 48),
      ...men(10, 10, 3, 1, 32),
      ...men(20, 10, 2, 1, 32),
      // Two enemies and an ally on the same ground.
      ...men(12, 12, 5, 2, 64),
      ...men(18, 12, 6, 3, 80),
      ...men(14, 14, 3, 4, 32),
    ],
  );
  expect(read).toEqual([
    [0, 9, [1], 1, 1],
    [1, 3, [4], 4, 1],
    [2, 11, [2, 3], 3, 4],
  ]);
});

test("managers wear their card alone and one card with a count per role when they stand close", async ({
  page,
}) => {
  const seats = [1, 90, 91, 4060, 4000, 23, 0, 0, 1, 0]; // a Vassal building a road
  const look = await board(page, {
    seats,
    castles: [
      ...steward(1, 4000, 4000),
      ...steward(2, 4040, 4060),
      ...steward(3, 3970, 4010),
    ],
    armies: army(7, 4000, 3960),
  });
  await look({ zoom: 0.003 });
  const group = page.locator(".manager-group");
  await expect(group).toHaveCount(1);
  await expect(group).toHaveText("3 Stewards1 General1 Vassal");
  await expect(group).toHaveAccessibleName(/3 Stewards, 1 General, 1 Vassal/);
  await expect(page.locator(".steward-card, .army-token")).toHaveCount(0);
  // A click on a group goes to its ground instead of selecting one of them.
  const click = await group.evaluate((node) => {
    const { board } = window as unknown as { board: Board };
    const box = node.getBoundingClientRect();
    const at = [box.x + box.width / 2, box.y + box.height / 2] as const;
    return [board.entity(...at), board.pick(...at)];
  });
  expect(click[0]).toBeNaN();
  expect(click[1]).not.toBeNull();

  const close = await look({ zoom: 0.09 });
  expect(of(close, "managers")).toHaveLength(5);
  await expect(group).toHaveCount(0);
  await expect(page.locator(".steward-card")).toHaveCount(4);
  await expect(page.locator(".steward-card", { hasText: "road" })).toHaveCount(
    1,
  );
  await expect(page.locator(".army-token")).toContainText("42");
});
