import { expect } from "@playwright/test";
import { test } from "../../server.js";

for (const [tier, zoom, level] of [
  ["markers", 0.04, 1],
  ["map", 0.012, 2],
  ["continent", 0.002, 2],
] as const) {
  test(`${tier} shows scouts and workers even beside a fight`, async ({
    page,
  }) => {
    await page.route("**/board-test", (route) =>
      route.fulfill({
        contentType: "text/html",
        body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
      }),
    );
    await page.goto("/board-test");
    const result = await page.evaluate(
      async ({ zoom, level }) => {
        // @ts-expect-error Served browser module.
        const { initStrategic } = await import("/navigation/strategic.js");
        const rows = [
          40,
          4000,
          4000,
          1,
          0x4191f5,
          32,
          4001,
          4000,
          2,
          0xe0302a,
          26,
          4000 + 2 / zoom,
          4000,
          1,
          0x4191f5,
        ];
        for (let i = 0; i < 10; i++) {
          rows.push(
            56,
            4000 - 3 / zoom,
            4000,
            1,
            0x4191f5,
            48,
            4001 - 3 / zoom,
            4000,
            2,
            0xe0302a,
          );
        }
        const s = initStrategic(
          {
            disabled: true,
            canvas: document.createElement("canvas"),
            revision: 0,
          },
          { records: () => rows, revision: () => 1 },
        );
        s.frame([8000, 8000, 4000, 4000, 1280, 720, zoom, level]);
        const canvas =
          document.querySelector<HTMLCanvasElement>("#strategic-scene");
        const ctx = canvas?.getContext("2d");
        if (!canvas || !ctx) throw new Error("Missing strategic canvas");
        return JSON.parse(canvas.dataset.picks ?? "[]").map(
          ({ x, y, count }: { x: number; y: number; count: number }) => {
            // The ring is split in owner colours: find each anywhere in the symbol.
            const has = ([r, g, b]: number[]) => {
              const block = ctx.getImageData(x - 21, y - 21, 43, 43).data;
              for (let i = 0; i < block.length; i += 4)
                if (block[i] === r && block[i + 1] === g && block[i + 2] === b)
                  return 1;
              return 0;
            };
            return [count, has([65, 145, 245]), has([224, 48, 42])];
          },
        );
      },
      { zoom, level },
    );
    // Both armies and both scouts show, each in its owner's colour, and the
    // worker stays its own symbol.
    const men = (own: number) =>
      result
        .filter((row: number[]) => row[1 + own] === 1)
        .reduce((sum: number, [count = 0]: number[]) => sum + count, 0);
    expect(men(0)).toBe(12);
    expect(men(1)).toBe(11);
    expect(result).toContainEqual([1, 1, 0]);
  });
}

test("coloured land, inward glow at marker zoom and separate name plates for neighbouring hosts", async ({
  page,
}) => {
  await page.route("**/board-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/board-test");
  const read = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { initStrategic } = await import("/navigation/strategic.js");
    const rows = Array.from({ length: 400 }, () => [
      32, 2540, 2460, 1, 0x4191f5, 32, 2568, 2432, 2, 0xe0302a,
    ]).flat();
    const s = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => rows, revision: () => 1 },
    );
    // Names wider than the 143 px between the hosts, so the plates compete.
    const realm = "The Principality of Avalon ";
    window.dispatchEvent(
      new CustomEvent("aoe-seats", {
        detail: {
          viewer: 3,
          seats: new Map([
            [1, { realm: `${realm}I`, colour: 0x4191f5, stance: 0 }],
            [2, { realm: `${realm}II`, colour: 0xe0302a, stance: 0 }],
          ]),
        },
      }),
    );
    s.terrain({ samples: 64, cells: new Uint8Array(4096).fill(0x80) });
    s.holdings(
      Array.from({ length: 40 }, (_, i) => [
        2480,
        2480 + i,
        2520,
        0xf54141,
      ]).flat(),
    );
    const canvas =
      document.querySelector<HTMLCanvasElement>("#strategic-scene");
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) throw new Error("Missing strategic canvas");
    const plates: number[][] = [];
    const fill = ctx.fillText.bind(ctx);
    ctx.fillText = (text, x, y) => {
      if (text.startsWith(realm)) {
        const half = ctx.measureText(text).width / 2 + 6;
        plates.push([x - half, y - 9, x + half, y + 9]);
      }
      fill(text, x, y);
    };
    s.frame([5000, 5000, 2500, 2500, 1280, 720, 0.04, 1]);
    const pixel = (x: number) =>
      Array.from(ctx.getImageData(x, 360, 1, 1).data);
    ctx.fillText = fill;
    const first = {
      land: pixel(300),
      edge: pixel(548),
      centre: pixel(640),
      plates,
    };
    const pick = JSON.parse(canvas.dataset.picks ?? "[]")[0];
    if (!pick) throw new Error("Missing host");
    const tokenCorner = Array.from(
      ctx.getImageData(pick.x - 40, pick.y + 25, 1, 1).data,
    );
    // Pan by 32 backing pixels, then replace the authorised runs at fixed zoom.
    s.frame([5000, 5000, 2506.25, 2493.75, 1280, 720, 0.04, 1]);
    const shifted = pixel(516);
    s.holdings([]);
    s.frame([5000, 5000, 2506.25, 2493.75, 1280, 720, 0.04, 1]);
    return { ...first, shifted, cleared: pixel(516), tokenCorner };
  });
  expect(read.land).toEqual([124, 164, 82, 255]);
  expect((read.edge[0] ?? 0) - (read.centre[0] ?? 0)).toBeGreaterThan(15);
  expect(read.tokenCorner).toEqual(read.land);
  expect(read.shifted).toEqual(read.edge);
  expect(read.cleared).toEqual(read.land);
  expect(read.plates).toHaveLength(2);
  type Rect = [number, number, number, number];
  const [a, b] = read.plates as [Rect, Rect];
  expect(a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1]).toBe(
    true,
  );
});

test("relief and water blend across sample boundaries without transparent banks", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const ramp = await page.evaluate(async () => {
    const { paintTerrain } = await import(
      "/navigation/landscape/terrain.js" as string
    );
    const cells = Uint8Array.from({ length: 256 }, (_, i) =>
      i % 16 < 8 ? 0xa6 : 0x6b,
    );
    const ctx = paintTerrain({ samples: 16, cells }).getContext("2d");
    return Array.from({ length: 8 }, (_, i) =>
      Array.from(ctx.getImageData(12 + i, 16, 1, 1).data as Uint8ClampedArray),
    );
  });
  const red = ramp.map(([r]) => r ?? 0);
  expect(red).toEqual([...red].sort((a, b) => b - a));
  expect(new Set(red).size).toBeGreaterThanOrEqual(6);
  expect(ramp.map((p) => p[3])).toEqual(Array(8).fill(255));
});

async function settlementBoard(
  page: import("@playwright/test").Page,
  records = [40, 4290, 4290, 1, 0x4191f5],
) {
  await page.route("**/board-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/board-test");
  return page.evaluateHandle(async (rows) => {
    const { initStrategic } = await import(
      "/navigation/strategic.js" as string
    );
    return initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => rows, revision: () => 1 },
    );
  }, records);
}

test("clicking the scout below a capital focuses the scout", async ({
  page,
}) => {
  const board = await settlementBoard(page);
  const target = await board.evaluate((s) => {
    const houses = Array.from({ length: 81 }, (_, id) => {
      const x = 3996 + (id % 9);
      const y = 3996 + Math.floor(id / 9);
      return [id, x - 0.5, y - 0.5, x + 0.5, y + 0.5, 1, 0x4191f5, 1, -1, 1];
    });
    s.settlements(houses.flat());
    s.frame([8000, 8000, 4000, 4000, 1280, 720, 0.002, 2]);
    const canvas =
      document.querySelector<HTMLCanvasElement>("#strategic-scene");
    if (canvas?.dataset.settlements !== "1") throw new Error("Missing capital");
    const [dot] = JSON.parse(canvas.dataset.picks ?? "[]");
    return s.pick(dot.x, dot.y);
  });
  expect(target).toEqual([4290, 4290]);
});

test("an isolated Castle outranks a larger village at marker zoom", async ({
  page,
}) => {
  const board = await settlementBoard(page);
  const target = await board.evaluate((s) => {
    s.settlements([
      ...[1, 99, 99, 100, 101, 1, 0xe0302a, 0, -1, 2],
      ...[2, 100, 99, 101, 101, 1, 0xe0302a, 0, -1, 2],
      ...[3, 104, 104, 108, 108, 16, 0x4191f5, 0, -1, 3],
    ]);
    s.frame([8000, 8000, 106, 106, 1280, 720, 0.04, 1]);
    return s.pick(640, 360);
  });
  expect(target).toEqual([106, 106]);
  await expect(page.locator(".settlement-label").last()).toHaveAttribute(
    "data-kind",
    "Castle",
  );
});

test("far camera frames at 1080p with 64000 soldiers", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.route("**/board-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1920px;height:1080px"></canvas>',
    }),
  );
  await page.goto("/board-test");
  const result = await page.evaluate(async () => {
    const { initStrategic } = await import(
      "/navigation/strategic.js" as string
    );
    const rows: number[] = [];
    for (let i = 0; i < 320; i++) {
      for (let j = 0; j < 200; j++) {
        rows.push(
          40,
          3000 + (i % 20) * 100,
          3200 + Math.floor(i / 20) * 100,
          1,
          0x4191f5,
        );
      }
    }
    const s = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => rows, revision: () => 1 },
    );
    const draw = (i: number) =>
      s.frame([8000, 8000, 4000 + i, 4000, 1920, 1080, 0.006, 2]);
    for (let i = 0; i < 10; i++) draw(i);
    const start = performance.now();
    for (let i = 0; i < 100; i++) draw(i);
    const ms = (performance.now() - start) / 100;
    const canvas =
      document.querySelector<HTMLCanvasElement>("#strategic-scene");
    return { ms, picks: JSON.parse(canvas?.dataset.picks ?? "[]").length };
  });
  console.log("far frame", result);
  expect(result.picks).toBeGreaterThan(0);
});

test("an army disc wins over the nearby scout's extended click target", async ({
  page,
}) => {
  const rows = Array.from({ length: 6400 }, () => [
    40, 4000, 4000, 1, 0x4191f5,
  ]).flat();
  rows.push(40, 4110, 3890, 1, 0x4191f5);
  const board = await settlementBoard(page, rows);
  const targets = await board.evaluate((s) => {
    s.frame([8000, 8000, 4000, 4000, 1280, 720, 0.01, 2]);
    // The scout is 141 CSS pixels to the right: too far to join the army.
    return [
      s.pick(684, 360),
      s.pick(700, 360),
      s.pick(765, 360),
      s.pick(781, 360),
    ];
  });
  expect(targets).toEqual([
    [4000, 4000],
    [4000, 4000],
    [4110, 3890],
    [4110, 3890],
  ]);
});
