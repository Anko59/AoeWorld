import { type Page, expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import {
  type Army,
  WORLD,
  armiesServer,
  watchMen,
} from "../rendering/fixtures/armies.js";
import {
  type Board,
  CENTRE,
  MINE,
  THEIRS,
  VILLAGER,
  board,
  men,
  of,
  overlaps,
  steward,
  sum,
} from "./seats/kingdom.js";

// The contract of the far view: everything groups by nearness and zoom under
// one rule, every group says how much it stands for, and symbols never overlap.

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
  // A reconnect to the same map starts from nothing and gets the chart again.
  await page.evaluate(() => {
    (window as unknown as { board: Board }).board.reset();
  });
  await expect.poll(() => counts(0.02)).toEqual([49, 1]);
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

// Two armies near the middle and two further out, more than the 512 tiles the
// client may ask for away from each other: men who come one by one near the
// camera, and only as counts elsewhere.
const host = (): Army[] => [
  { x: WORLD / 2 - 60, y: WORLD / 2 + 4, men: 40 },
  { x: WORLD / 2 + 60, y: WORLD / 2 + 4, men: 30 },
  { x: WORLD / 2 - 396, y: WORLD / 2 + 4, men: 50 },
  { x: WORLD / 2 + 404, y: WORLD / 2 + 4, men: 60 },
];
const ALL = 180;
const camera = (page: Page, x: number) =>
  page.evaluate(
    (hash) => {
      location.hash = hash;
    },
    `x=${x}&y=${WORLD / 2}&zoom=.012`,
  );

test("with the fog off a camera on the move shows every enemy exactly once, also while the server is slow to answer", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await gameAssets(page);
  const server = await armiesServer(page, host());
  const middle = WORLD / 2;
  await page.goto(`/?play=1#x=${middle}&y=${middle}&zoom=.012`);
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "map");
  const shown = await watchMen(page);
  // The server repeats its counts of the whole map, as the game does.
  await expect
    .poll(() => {
      server.report();
      return shown();
    })
    .toContain(JSON.stringify([1, ALL, 0]));
  const steady = await watchMen(page);
  for (const x of [middle - 300, middle, middle + 300, middle - 300]) {
    server.hold(true);
    await camera(page, x);
    await expect.poll(server.waiting).toBeGreaterThan(0);
    // The counts of the whole map keep coming while the answer is late.
    server.report();
    await page.waitForTimeout(400);
    expect(await steady(), `before the answer at ${x}`).toEqual([
      JSON.stringify([1, ALL, 0]),
    ]);
    server.hold(false);
    server.answer();
    await page.waitForTimeout(400);
    expect(await steady(), `after the answer at ${x}`).toEqual([
      JSON.stringify([1, ALL, 0]),
    ]);
  }
  // The run means nothing unless the armies really changed hands.
  const watched = (x: number) =>
    server.asked.map(([x0, , x1]) => x0 <= x && x < x1);
  for (const { x } of host()) {
    expect(watched(x)).toContain(true);
    expect(watched(x)).toContain(false);
  }
});

test("an enemy remembered in the fog shows once when the fog is lifted", async ({
  page,
}) => {
  await gameAssets(page);
  const armies = host();
  const [near] = armies as [Army];
  const server = await armiesServer(page, armies, false);
  await page.goto(`/?play=1#x=${WORLD / 2}&y=${WORLD / 2}&zoom=.012`);
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "map");
  const shown = await watchMen(page);
  // The server repeats its counts of the whole map, as the game does.
  await expect
    .poll(() => {
      server.report();
      return shown();
    })
    .toContain(JSON.stringify([1, ALL, 0]));
  // The nearest army walks into the fog: remembered, no longer in sight.
  near.men = 0;
  server.snapshot();
  await expect.poll(shown).toContain(JSON.stringify([1, ALL - 40, 40]));
  // The fog is lifted and the server tells of it again.
  near.men = 40;
  server.fog(true);
  server.snapshot();
  await page.waitForTimeout(500);
  const steady = await watchMen(page);
  await camera(page, WORLD / 2 + 300);
  await expect.poll(() => server.asked.length).toBeGreaterThan(1);
  await page.waitForTimeout(500);
  expect(await steady()).toEqual([JSON.stringify([1, ALL, 0])]);
});

test("an army at the edge of the detailed stream shows every man once", async ({
  page,
}) => {
  await gameAssets(page);
  // The stream covers 512 tiles around the camera, here 1797 to 2309. The cells
  // of the count are 16 tiles wide, so both edges cut through one: at 1792 with
  // men the stream leaves out, and at 2304 with men it brings.
  const [middle, x] = [WORLD / 2, WORLD / 2 + 5];
  const [left, right] = [1794, 2306];
  const server = await armiesServer(page, [
    { x: left, y: middle + 4, men: 40 },
    { x: right, y: middle + 4, men: 30 },
  ]);
  await page.goto(`/?play=1#x=${x}&y=${middle}&zoom=.012`);
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "map");
  const shown = await watchMen(page);
  await expect
    .poll(() => {
      server.report();
      return shown();
    })
    .toContain(JSON.stringify([1, 70, 0]));
  const steady = await watchMen(page);
  server.report();
  await page.waitForTimeout(600);
  expect(await steady()).toEqual([JSON.stringify([1, 70, 0])]);
  // Each army stands on the other side of the edge than the middle of its cell.
  const [x0, , x1] = server.asked.at(-1) ?? [0, 0, 0];
  expect(x0).toBeGreaterThan(left);
  expect(x0).toBeLessThanOrEqual(1800);
  expect(x1).toBeGreaterThan(right);
  expect(x1).toBeLessThanOrEqual(2312);
});
