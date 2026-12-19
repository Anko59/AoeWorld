import { readLayout } from "../capture2320/layout.js";
import { expect, type Page, type TestInfo } from "@playwright/test";
import { test } from "../../server.js";

const BLOWS = 2 ** 20;

test("a fight needs enemies of different alliance networks, one of them trading blows", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async (BLOWS: number) => {
    const { findFights } = await import(
      "/navigation/landscape/fights.js" as string
    );
    const { groupArmies } = await import(
      "/navigation/landscape/groups.js" as string
    );
    const squad = (owner: number, x: number, men: number, blows = false) =>
      Array.from({ length: men }, () => [
        16 | (blows ? BLOWS : 0),
        x,
        2500,
        owner,
        0xf54141,
      ]).flat();
    const contacts = (records: number[]) => {
      const scouts: object[] = [];
      return [...groupArmies(records, scouts), ...scouts];
    };
    const sides = (
      records: number[],
      teamOf?: (owner: number) => number,
    ): number[][] =>
      findFights(contacts(records), teamOf).map(
        (f: { sides: { count: number }[] }) => f.sides.map((s) => s.count),
      );
    // Owners 1 and 2 are allies (team 1); owner 3 is their enemy.
    const team = (owner: number) => (owner === 2 ? 1 : owner);
    return {
      standing: sides([...squad(1, 2500, 30), ...squad(2, 2510, 30)]),
      hitting: sides([...squad(1, 2500, 30), ...squad(2, 2510, 30, true)]),
      allies: sides(
        [...squad(1, 2500, 30, true), ...squad(2, 2510, 30, true)],
        team,
      ),
      ambush: sides(
        [
          ...squad(1, 2500, 30),
          ...squad(2, 2505, 25),
          ...squad(3, 2510, 20, true),
        ],
        team,
      ),
    };
  }, BLOWS);
  // Two realms standing close, nobody hitting: no badge.
  expect(read.standing).toEqual([]);
  expect(read.hitting).toEqual([[30, 30]]);
  // Two allied armies chilling, or even fighting alongside each other.
  expect(read.allies).toEqual([]);
  // The allies are one side of the fight, not two.
  expect(read.ambush).toEqual([[55, 20]]);
});

test("land past the exact span bound is drawn in coarse cells, every row of them", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const alpha = await page.evaluate(async () => {
    const { initHoldings } = await import(
      "/navigation/landscape/holdings.js" as string
    );
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 128;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Missing context");
    const layer = initHoldings();
    // One run on an 8-tile grid: it covers the 8 rows 16..23.
    layer.update([20, 16, 80, 0x4080ff], 8);
    layer.draw(ctx, () => ctx.setTransform(1, 0, 0, 1, 0, 0), 1, true, 2, 1);
    const at = (x: number, y: number) => ctx.getImageData(x, y, 1, 1).data[3];
    return { inside: [at(50, 17), at(50, 22)], outside: at(50, 40) };
  });
  expect(alpha.inside.every((a) => (a ?? 0) >= 8)).toBe(true);
  expect(alpha.outside).toBeLessThan(3);
});

test("realm names stand on their land, the strongest first and largest, only where they fit", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async () => {
    const { initHoldings } = await import(
      "/navigation/landscape/holdings.js" as string
    );
    const { createSpace } = await import(
      "/navigation/landscape/space.js" as string
    );
    const canvas = document.createElement("canvas");
    canvas.width = 1280;
    canvas.height = 720;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Missing context");
    const rows: number[] = [];
    const land = (
      x0: number,
      y0: number,
      x1: number,
      y1: number,
      c: number,
    ) => {
      for (let y = y0; y < y1; y++) rows.push(x0, y, x1, c);
    };
    land(100, 100, 400, 140, 0x4191f5);
    land(600, 300, 640, 340, 0xe0302a);
    land(900, 500, 904, 501, 0x40a040);
    const layer = initHoldings();
    layer.update(rows);
    const space = createSpace();
    space.clear(1280, 720);
    const named: [string, number][] = [];
    const fill = ctx.fillText.bind(ctx);
    ctx.fillText = (text, x, y) => {
      named.push([text, Number.parseFloat(ctx.font.replace(/^\D*/, ""))]);
      fill(text, x, y);
    };
    const who: Record<number, object> = {
      0x4191f5: { name: "Alpha", share: 1, star: true },
      0xe0302a: { name: "Bravo", share: 0.25, star: false },
      0x40a040: { name: "Charlie of the far northern marches", share: 0.1 },
    };
    const drawn = layer.labels(
      ctx,
      ([x, y]: number[]) => [x, y],
      1,
      0.5,
      space,
      (colour: number) => who[colour],
    );
    return { drawn, named };
  });
  expect(read.drawn).toBe(2);
  expect(read.named.map(([text]: [string, number]) => text)).toEqual([
    "★ ALPHA",
    "BRAVO",
  ]);
  expect(read.named[0]?.[1]).toBeGreaterThan(read.named[1]?.[1] ?? 99);
});

const MINE = 0x4191f5;
const OTHERS = [0xe0302a, 0x3fb34f, 0xe8c230];
type Unit = [number, number, number, number, number];
type Symbol = {
  layer: "units" | "buildings" | "resources";
  lane: number;
  x: number;
  y: number;
  r: number;
  count: number;
};

// A seeded generator keeps the crowded fixture identical in every run.
const random = (seed: number) => () => {
  seed = (seed * 1664525 + 1013904223) >>> 0;
  return seed / 2 ** 32;
};

// World tile that projects to backing pixel (sx, sy) for a 1280 x 720 frame.
const world = (zoom: number, sx: number, sy: number): [number, number] => {
  const a = (sx - 640) / (128 * zoom);
  const b = (sy - 360) / (64 * zoom);
  return [500 + (a + b) / 2, 500 + (b - a) / 2];
};

const men = (
  zoom: number,
  sx: number,
  sy: number,
  count: number,
  owner: number,
) =>
  Array.from({ length: count }, (): Unit => {
    const [x, y] = world(zoom, sx, sy);
    return [
      48 + (owner === 1 ? 8 : 0),
      x,
      y,
      owner,
      owner === 1 ? MINE : (OTHERS[owner - 2] ?? 0),
    ];
  });

// Rows of ten: id, x0, y0, x1, y1, kind, colour, owned, native, owner.
const houses = (
  n: number,
  x: number,
  y: number,
  owner: number,
  first: number,
) =>
  Array.from({ length: n }, (_, i) => [
    first + i,
    x + (i % 20),
    y + Math.floor(i / 20),
    x + (i % 20) + 1,
    y + Math.floor(i / 20) + 1,
    1,
    owner === 1 ? MINE : (OTHERS[owner - 2] ?? 0),
    owner === 1 ? 1 : 0,
    -1,
    owner,
  ]);

async function crowded(
  page: Page,
  zoom: number,
  level: number,
  info: TestInfo,
) {
  const next = random(7);
  const at = (): [number, number] => [150 + next() * 980, 110 + next() * 500];
  const units = Array.from({ length: 150 }, (_, i) => {
    const [sx, sy] = at();
    return men(zoom, sx, sy, 6 + Math.floor(next() * 40), 1 + (i % 4));
  }).flat();
  const rows = Array.from({ length: 40 }, (_, i) => {
    const [x, y] = world(zoom, ...at());
    return houses(
      60 + Math.floor(next() * 40),
      Math.floor(x),
      Math.floor(y),
      1 + (i % 4),
      i * 1000,
    );
  }).flat(2);
  const nodes = [
    ...Array.from({ length: 400 }, () => [1, ...world(zoom, ...at())]),
    ...Array.from({ length: 60 }, () => [4, ...world(zoom, ...at())]),
    ...Array.from({ length: 80 }, (_, i) => [
      [0, 2, 3][i % 3],
      ...world(zoom, ...at()),
    ]),
  ].flatMap(([kind, x, y], i) => [kind ?? 0, x ?? 0, y ?? 0, i, 0]);
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas><section id="bottom-panel"><div id="commands"></div><div id="selection" data-count="0"></div></section>',
    }),
  );
  await page.goto("/landscape-test");
  const places = await page.evaluate(
    async ({ flat, rows, nodes, frame }) => {
      // @ts-expect-error Served browser module.
      const { initStrategic } = await import("/navigation/strategic.js");
      // @ts-expect-error Served browser module.
      const { groupBases } = await import("/navigation/landscape/bases.js");
      const s = initStrategic(
        {
          disabled: true,
          canvas: document.createElement("canvas"),
          revision: 0,
        },
        { records: () => flat, revision: () => 1 },
      );
      s.settlements(rows);
      s.resources(nodes);
      s.frame(frame);
      return groupBases(rows).length as number;
    },
    {
      flat: units.flat(),
      rows: rows.flat(),
      nodes,
      frame: [8000, 8000, 500, 500, 1280, 720, zoom, level],
    },
  );
  const canvas = page.locator("#strategic-scene");
  await expect(canvas).toHaveAttribute("data-picks", /./);
  // Dismiss the intro overlay so the capture shows the layout alone.
  await page
    .getByRole("button", { name: "Skip" })
    .click({ timeout: 2000 })
    .catch(() => undefined);
  await info.attach(`crowded-${zoom}`, {
    body: await canvas.screenshot(),
    contentType: "image/png",
  });
  await expect(canvas).toHaveAttribute("data-symbols", /./);
  const symbols = JSON.parse(
    (await canvas.getAttribute("data-symbols")) ?? "[]",
  ) as Symbol[];
  return { symbols, places };
}

// Units and buildings share one lane, so no two symbols of those layers touch whatever
// their owner; resources never overlap within a kind (a forest and a fish may).
// Touching is allowed, overlapping is not.
const overlapping = (symbols: Symbol[]) => {
  const found: string[] = [];
  symbols.forEach((a, i) =>
    symbols.slice(i + 1).forEach((b) => {
      if (a.layer !== b.layer || a.lane !== b.lane) return;
      if (Math.hypot(a.x - b.x, a.y - b.y) < a.r + b.r - 0.5)
        found.push(JSON.stringify([a, b]));
    }),
  );
  return found;
};

for (const [zoom, level] of [
  [0.04, 1],
  [0.02, 2],
  [0.008, 2],
] as const) {
  test(`far view at zoom ${zoom}: no two symbols of a layer and lane overlap, nothing vanishes`, async ({
    page,
  }, info) => {
    const { symbols, places } = await crowded(page, zoom, level, info);
    const layer = (name: string) => symbols.filter((s) => s.layer === name);
    expect(overlapping(symbols)).toEqual([]);
    const layout = await readLayout(page);
    expect(layout.hits).toEqual({});
    expect(layout.failed).toBe(0);
    // Buildings group instead of disappearing: the symbols hold every place.
    const held = layer("buildings").reduce((sum, s) => sum + s.count, 0);
    expect(layer("buildings").length).toBeGreaterThan(0);
    expect(
      held,
      "every settlement in view is inside some building symbol",
    ).toBe(places);
    // The crowd merged on overlap alone: several symbols remain per layer.
    expect(layer("units").length).toBeGreaterThan(1);
    expect(layer("units").some((s) => s.count > 40)).toBe(true);
    const nodes = layer("resources").reduce((sum, s) => sum + s.count, 0);
    expect(nodes, "resource nodes are grouped, none dropped").toBeGreaterThan(
      0,
    );
  });
}

test("resources draw under units", async ({ page }) => {
  const frame = [8000, 8000, 500, 500, 1280, 720, 0.04, 1];
  const [tx, ty] = world(0.04, 640, 360);
  const trees = Array.from({ length: 300 }, (_, i) => [1, tx, ty, i, 0]).flat();
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas><section id="bottom-panel"><div id="commands"></div><div id="selection" data-count="0"></div></section>',
    }),
  );
  await page.goto("/landscape-test");
  await page.evaluate(
    async ({ flat, nodes, frame }) => {
      // @ts-expect-error Served browser module.
      const { initStrategic } = await import("/navigation/strategic.js");
      const s = initStrategic(
        {
          disabled: true,
          canvas: document.createElement("canvas"),
          revision: 0,
        },
        { records: () => flat, revision: () => 1 },
      );
      s.settlements([]);
      s.resources(nodes);
      s.frame(frame);
    },
    { flat: men(0.04, 640, 360, 6, 1).flat(), nodes: trees, frame },
  );
  const canvas = page.locator("#strategic-scene");
  await expect(canvas).toHaveAttribute("data-symbols", /./);
  const symbols = JSON.parse(
    (await canvas.getAttribute("data-symbols")) ?? "[]",
  ) as Symbol[];
  const unit = symbols.find((s) => s.layer === "units");
  const forest = symbols.find((s) => s.layer === "resources");
  if (!unit || !forest) throw new Error(JSON.stringify(symbols));
  expect(forest.r).toBeGreaterThan(unit.r);
  // Walk the unit's player ring: every pixel stays player blue, so no tree is over it.
  const ring = await canvas.evaluate(
    (element: HTMLCanvasElement, at) => {
      const context = element.getContext("2d");
      let blue = 0; // leaf pixels found on the ring
      let leaf = 0;
      for (let i = 0; i < 72; i++) {
        const a = (i / 72) * Math.PI * 2;
        const d = context?.getImageData(
          Math.round(at.x + Math.cos(a) * at.ring),
          Math.round(at.y + Math.sin(a) * at.ring),
          1,
          1,
        ).data;
        if (d && d[0] === 183 && d[1] === 211 && d[2] === 137) blue++;
      }
      // Beyond the bubble the forest is there to be seen.
      for (let x = at.x - 60; x < at.x + 60; x += 2) {
        for (let y = at.y - 60; y < at.y + 60; y += 2) {
          const d = context?.getImageData(x, y, 1, 1).data;
          if (d && d[0] === 183 && d[1] === 211 && d[2] === 137) leaf++;
        }
      }
      return { blue, leaf };
    },
    { x: unit.x, y: unit.y, ring: unit.r - 1.25 },
  );
  expect(ring.leaf, "the forest symbol is drawn").toBeGreaterThan(0);
  expect(ring.blue, "no leaf pixel on the unit ring").toBe(0);
});
