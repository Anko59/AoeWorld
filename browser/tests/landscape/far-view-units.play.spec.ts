import { expect } from "@playwright/test";
import { test } from "../../server.js";

const MINE = 0x4191f5;
const state = [8000, 8000, 500, 500, 1280, 720, 0.04, 1];
type Unit = [kind: number, x: number, y: number, id: number, colour: number];
type Pick = {
  x: number;
  y: number;
  count: number;
  side: number;
};

// World tile that projects to backing pixel (sx, sy) with the state above.
const world = (sx: number, sy: number): [number, number] => {
  const a = (sx - 640) / 2.56;
  const b = (sy - 360) / 1.28;
  return [500 + (a + b) / 2, 500 + (b - a) / 2];
};
const group = (
  sx: number,
  sy: number,
  count: number,
  colour: number,
  kind = 2,
  flags = 0,
) =>
  Array.from({ length: count }, (): Unit => {
    const [x, y] = world(sx, sy);
    // Field 3 is the owning player; groups are binned per owner and cell.
    return [
      (kind + 1) * 16 + flags + (colour === MINE ? 8 : 0),
      x,
      y,
      colour === MINE ? 1 : 2,
      colour,
    ];
  });

async function far(
  page: import("@playwright/test").Page,
  css: number,
  units: Unit[],
  places: number[] = [],
  frame: number[] = state,
) {
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:${css}px;height:${(css * 720) / 1280}px"></canvas><section id="bottom-panel"><div id="commands"></div><div id="selection" data-count="0"></div></section>`,
    }),
  );
  await page.goto("/landscape-test");
  await page.evaluate(
    async ({ frame, flat, rows }) => {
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
      s.settlements(rows);
      s.frame(frame);
    },
    { frame, flat: units.flat(), rows: places },
  );
  const canvas = page.locator("#strategic-scene");
  await expect(canvas).toHaveAttribute("data-picks", /./);
  return async () =>
    JSON.parse((await canvas.getAttribute("data-picks")) ?? "[]") as Pick[];
}

test("unit group occupancy follows CSS pixels when the canvas backing differs", async ({
  page,
}) => {
  // CSS width 640 against a 1280 backing store: scale 0.5. A building sits at the
  // spot where a half-scale (wrong) check of the small group would land.
  const [bx, by] = world(418, 242);
  const picks = await far(
    page,
    640,
    [...group(800, 500, 6, MINE)],
    [10, bx - 1, by - 1, bx + 1, by + 1, 0, MINE, 1, 109, 1],
  );
  const found = await picks();
  expect(
    found.map((p) => p.count),
    JSON.stringify(found),
  ).toEqual([6]);
  await expect(page.locator("#strategic-scene")).toHaveAttribute(
    "data-settlements",
    "1",
  );
});

test("only one actor scan is needed across camera animation frames", async ({
  page,
}) => {
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/landscape-test");
  const work = await page.evaluate(async (frame) => {
    Object.defineProperty(performance, "now", { value: () => 42 });
    // @ts-expect-error Served browser module.
    const { initStrategic } = await import("/navigation/strategic.js");
    let reads = 0;
    const s = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      {
        records: () => {
          reads++;
          return [];
        },
        revision: () => 1,
      },
    );
    const scene = document.getElementById("scene");
    const cockpit = document.getElementById("strategic-cockpit");
    if (!scene || !cockpit)
      throw new Error("Strategic scene or cockpit missing");
    const width = scene.clientWidth;
    const rect = cockpit.getBoundingClientRect.bind(cockpit);
    let synchronousMeasurements = 0;
    Object.defineProperty(scene, "clientWidth", {
      get() {
        synchronousMeasurements++;
        return width;
      },
    });
    cockpit.getBoundingClientRect = () => {
      synchronousMeasurements++;
      return rect();
    };
    for (let i = 0; i < 12; i++) {
      frame[2] = 500 + i;
      s.frame(frame);
    }
    return { scans: reads, synchronousMeasurements };
  }, state);
  expect(work.scans).toBe(1);
  expect(work.synchronousMeasurements).toBe(0);
});

test("far groups refresh their native portraits when the match roster arrives or changes", async ({
  page,
}) => {
  for (const prefix of ["", "buildings/"]) {
    await page.route(`**/asset-pack/${prefix}interface.json`, (route) =>
      route.fulfill({ status: 404 }),
    );
  }
  await page.route("**/asset-pack/civilisations/interface.json", (route) =>
    route.fulfill({
      json: {
        units: Object.fromEntries(
          [3001, 3002].map((id) => [
            id,
            {
              page: `test-${id}.svg`,
              x: 0,
              y: 0,
              width: 32,
              height: 32,
              page_width: 32,
              page_height: 32,
            },
          ]),
        ),
      },
    }),
  );
  for (const [id, fill] of [
    [3001, "magenta"],
    [3002, "cyan"],
  ] as const) {
    await page.route(`**/asset-pack/civilisations/test-${id}.svg`, (route) =>
      route.fulfill({
        contentType: "image/svg+xml",
        body: `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="${fill}"/></svg>`,
      }),
    );
  }

  // Native codes start after the stock roster (the Master of Coin now occupies slot 72).
  const catalog = "../../../web/interface/menu/catalog.js";
  const { trainingKinds } = await import(catalog);
  const code: number = trainingKinds.length;
  await far(page, 1280, group(800, 500, 100, MINE, code));
  for (const [id, colour] of [
    [3001, [255, 0, 255, 255]],
    [3002, [0, 255, 255, 255]],
  ] as const) {
    await page.evaluate(
      async ({ id, code }) => {
        // @ts-expect-error Served browser module.
        const { installNative } = await import("/interface/menu/catalog.js");
        // @ts-expect-error Served browser module.
        const { initArt, artReady } = await import("/interface/ui-art.js");
        if (id === 3001) {
          initArt();
          await artReady;
        }
        installNative([[0, code, id, 0, 0, 0, 0, 0, `Unit ${id}`]]);
      },
      { id, code },
    );
    const canvas = page.locator("#strategic-scene");
    await expect
      .poll(() =>
        canvas.evaluate((element) => {
          const row = (
            JSON.parse(element.getAttribute("data-picks") ?? "[]") as Pick[]
          )[0];
          if (!row) return [];
          const context = (element as HTMLCanvasElement).getContext("2d");
          return Array.from(
            context?.getImageData(row.x, row.y, 1, 1).data ?? [],
          );
        }),
      )
      .toEqual(colour);
  }
});

test("the installed interface pack supplies every stock far portrait", async ({
  page,
}) => {
  const pack = await page.request.get("/asset-pack/buildings/interface.json");
  test.skip(!pack.ok(), "The Definitive Edition pack is private");
  await far(page, 1280, []);
  const missing = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { trainingKinds } = await import("/interface/menu/catalog.js");
    // @ts-expect-error Served browser module.
    const art = await import("/interface/ui-art.js");
    const { initArt, artReady, kindSprite } = art;
    initArt();
    await artReady;
    return (trainingKinds as string[]).filter((kind) => !kindSprite(kind));
  });
  expect(missing, `Missing stock portraits: ${missing.join(", ")}`).toEqual([]);
});

test("army bubble area follows headcount: a lone man is a token, 800 are unmistakable", async ({
  page,
}) => {
  await page.route("**/tiers-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<canvas></canvas>" }),
  );
  await page.goto("/tiers-test");
  const sizes = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { armyDiameter } = await import("/navigation/landscape/units.js");
    return [1, 100, 800, 5000, 40000].map((n) => Math.round(armyDiameter(n)));
  });
  expect(sizes).toEqual([26, 46, 88, 125, 167]);
});

test("equal armies show equal owner-coloured rings", async ({ page }) => {
  const OTHER = 0xe0302a;
  const picks = await far(page, 1280, [
    ...group(400, 300, 500, MINE),
    ...group(900, 500, 500, OTHER),
  ]);
  const found = await picks();
  const mine = found.find((p) => p.side === 0);
  const other = found.find((p) => p.side === 2);
  if (!mine || !other) throw new Error(JSON.stringify(found));
  // A 500-man bubble is 78 px wide: sample the middle of its 5 px player ring.
  const rim = (x: number, y: number) =>
    page
      .locator("#strategic-scene")
      .evaluate(
        (canvas: HTMLCanvasElement, at) =>
          Array.from(
            canvas.getContext("2d")?.getImageData(at[0] ?? 0, at[1] ?? 0, 1, 1)
              .data ?? [],
          ),
        [Math.round(x), Math.round(y)],
      );
  expect(await rim(mine.x - 36, mine.y)).toEqual([0x41, 0x91, 0xf5, 255]);
  expect(await rim(other.x - 36, other.y)).toEqual([224, 48, 42, 255]);
});

// Building rows of ten: id, x0, y0, x1, y1, kind, colour, owned, native, owner.
// A block of one-tile buildings, twenty to a row.
const block = (
  n: number,
  x: number,
  y: number,
  owner: number,
  kind = 1,
  first = 0,
) =>
  Array.from({ length: n }, (_, i) => [
    first + i,
    x + (i % 20),
    y + Math.floor(i / 20),
    x + (i % 20) + 1,
    y + Math.floor(i / 20) + 1,
    kind,
    MINE,
    owner === 1 ? 1 : 0,
    -1,
    owner,
  ]).flat();

test("settlements take a tier by buildings: capital, city, town or village", async ({
  page,
}) => {
  await page.route("**/bases-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<canvas></canvas>" }),
  );
  await page.goto("/bases-test");
  const rows = [
    ...block(1, 100, 100, 1, 0), // the first Town Center of owner 1 ...
    ...block(80, 100, 105, 1, 1, 1), // ... in 81 buildings: a capital
    ...block(300, 300, 100, 1, 1, 100), // 300 houses: a city
    ...block(60, 500, 100, 1, 1, 500), // town
    ...block(59, 700, 100, 1, 1, 600), // village
    ...block(500, 100, 300, 1, 23, 700), // roads and walls do not count
    ...block(5, 100, 300, 2, 0, 2000), // another realm: its own capital rule
    ...block(85, 600, 300, 3, 1, 3000), // no Town Center: the largest is capital
  ];
  const found = await page.evaluate(async (flat) => {
    // @ts-expect-error Served browser module.
    const { groupBases } = await import("/navigation/landscape/bases.js");
    return groupBases(flat).map(
      (b: { owner: number; size: number; tier: number }) => [
        b.owner,
        b.size,
        b.tier,
      ],
    );
  }, rows);
  expect(found).toEqual([
    [1, 300, 1],
    [1, 81, 0],
    [1, 60, 2],
    [1, 59, 3],
    [2, 5, 3],
    [3, 85, 0],
  ]);
});

test("map zoom draws bases by tier: houses vanish, the capital shows its realm", async ({
  page,
}) => {
  const frame = [8000, 8000, 500, 500, 1280, 720, 0.02, 2];
  const rows = [
    ...block(1, 498, 498, 1, 0),
    ...block(90, 499, 499, 1, 1, 1), // capital
    ...block(30, 590, 430, 1, 1, 200), // village: a dot
  ];
  await far(page, 1280, [], rows, frame);
  const canvas = page.locator("#strategic-scene");
  // Two bases are drawn; the 120 buildings are not.
  await expect(canvas).toHaveAttribute("data-settlements", "2");
});

test("a town says how many buildings it stands for at every zoom, and towns that merge add up", async ({
  page,
}) => {
  await page.addInitScript(() => {
    const written: string[] = [];
    Object.assign(window, { written });
    const fill = CanvasRenderingContext2D.prototype.fillText;
    CanvasRenderingContext2D.prototype.fillText = function (text, x, y) {
      written.push(text);
      fill.call(this, text, x, y);
    };
  });
  const rows = [
    ...block(1, 498, 498, 1, 0),
    ...block(90, 499, 499, 1, 1, 1),
    ...block(30, 590, 430, 1, 1, 200),
    ...block(1, 420, 580, 1, 1, 300), // a lone house needs no number
  ];
  const canvas = page.locator("#strategic-scene");
  for (const [zoom, level, counts] of [
    [0.04, 1, [91, 30, 1]],
    [0.02, 2, [91, 30, 1]],
    [0.002, 2, [122]],
  ] as const) {
    await far(page, 1280, [], rows, [
      8000,
      8000,
      500,
      500,
      1280,
      720,
      zoom,
      level,
    ]);
    const symbols = JSON.parse(
      (await canvas.getAttribute("data-symbols")) ?? "[]",
    ) as { layer: string; count: number }[];
    expect(
      symbols.filter((s) => s.layer === "bases").map((s) => s.count),
    ).toEqual(counts);
    const written = await page.evaluate(
      () => (window as unknown as { written: string[] }).written,
    );
    expect(written.filter((text) => /^\d+$/.test(text)).map(Number)).toEqual(
      expect.arrayContaining(counts.filter((count) => count > 1)),
    );
    expect(written).not.toContain("1");
  }
});

test("a realm with several unnamed towns is named once at its capital", async ({
  page,
}) => {
  await page.route("**/town-names", (route) =>
    route.fulfill({ contentType: "text/html", body: "<canvas></canvas>" }),
  );
  await page.goto("/town-names");
  const labels = await page.evaluate(
    async (rows) => {
      // @ts-expect-error Served browser module.
      const bases = await import("/navigation/landscape/bases.js");
      // @ts-expect-error Served browser module.
      const { createSpace } = await import("/navigation/landscape/space.js");
      const ctx = document.querySelector("canvas")?.getContext("2d");
      if (!ctx) throw Error("Missing canvas context");
      const names: string[] = [];
      ctx.fillText = (text, x) => {
        names.push(text);
        if (x > 200) throw Error("Named a secondary town");
      };
      const items = bases.baseItems(bases.groupBases(rows), false);
      const symbols = items.map((item: { x: number; y: number }) => {
        const group = { side: 0, ...item, ...bases.baseRule.open(item) };
        return { group, x: item.x, y: item.y, box: bases.baseBox(group) };
      });
      bases.nameBases(ctx, symbols, createSpace(), new Map([[1, "Ürümqi"]]));
      return names;
    },
    [
      ...block(81, 100, 100, 1, 0),
      ...block(300, 400, 100, 1, 1, 100),
      ...block(250, 700, 100, 1, 1, 500),
    ],
  );
  expect(labels).toEqual(["Ürümqi"]);
});
