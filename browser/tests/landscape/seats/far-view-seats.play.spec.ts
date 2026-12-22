import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("seat records and work names are read, and domain outlines close", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const rule = await page.evaluate(async () => {
    const r = await import("/navigation/landscape/seats/rules.js" as string);
    const d = await import("/navigation/landscape/holdings.js" as string);
    const outer = [
      [0, 0, 20, 0],
      [20, 10, 20, 20],
      [20, 20, 0, 20],
      [20, 0, 20, 10],
      [0, 20, 0, 0],
    ];
    const hole = [
      [5, 5, 15, 5],
      [15, 5, 15, 15],
      [15, 15, 5, 15],
      [5, 15, 5, 5],
    ];
    return {
      work: [23, 20, 7, 21, 15, 22, 14, 26, 1, 99].map(r.workLabel),
      rows: r.parseSeats([
        0, 5, 9, 10, 20, 68, 100, 0, 0, 0, 1, 6, 10, 30, 40, 23, 7, 8, 2, 0, 1,
        7, 11, 50, 60, -1, 0, 0, 0, 1,
      ]),
      loops: d.chainLoops([...outer, ...hole]).length,
      points: d.chainLoops(outer)[0].length,
    };
  });
  expect(rule.work).toEqual([
    "road",
    "bridge",
    "walls",
    "walls",
    "gate",
    "gate",
    "tower",
    "tower",
    "house",
    "works",
  ]);
  const row = { selected: false, work: null };
  expect(rule.rows).toEqual([
    { ...row, vassal: false, building: 5, unit: 9, x: 10, y: 20 },
    {
      ...row,
      vassal: true,
      building: 6,
      unit: 10,
      x: 30,
      y: 40,
      work: { kind: 23 },
    },
    {
      ...row,
      vassal: true,
      building: 7,
      unit: 11,
      x: 50,
      y: 60,
      selected: true,
    },
  ]);
  // Segments chain into closed loops of corners: a border and its hole.
  expect(rule.loops).toBe(2);
  expect(rule.points).toBe(5);
});

test("the selected manager's domain is painted on the far view, and the ground outside it stays bare", async ({
  page,
}) => {
  await page.route("**/seats-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/seats-test");
  const [inside, outside] = await page.evaluate(async () => {
    const { initStrategic } = await import(
      "/navigation/strategic.js" as string
    );
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 1 },
    );
    // The domain of unit 9, a square of 20 tiles, as unordered boundary runs.
    const edges = [490, 490, 510, 490, 490, 510, 510, 510];
    for (let y = 509; y >= 490; y--)
      edges.push(510, y, 510, y + 1, 490, y, 490, y + 1);
    strategic.zone(9, new Int32Array(edges));
    strategic.seats([0, 5, 9, 500, 500, 68, 100, 0, 0, 1]);
    strategic.frame([8000, 8000, 500, 500, 1280, 720, 0.04, 1]);
    const context = document
      .querySelector<HTMLCanvasElement>("#strategic-scene")
      ?.getContext("2d");
    // The pixel of a tile: 2.56 px across and 1.28 px down for each one.
    return [
      [508, 492],
      [560, 440],
    ].map(([x = 0, y = 0]) =>
      Array.from(
        context?.getImageData(
          Math.round(640 + 2.56 * (x - y)),
          Math.round(360 + 1.28 * (x + y - 1000)),
          1,
          1,
        ).data ?? [],
      ),
    );
  });
  await expect(page.locator("#strategic-scene")).toHaveAttribute(
    "data-domains",
    "1",
  );
  // The fill is gold, red well above blue; bare ground is neither.
  const gold = (pixel: number[] = []) => (pixel[0] ?? 0) - (pixel[2] ?? 0);
  expect(gold(inside)).toBeGreaterThan(25);
  expect(gold(outside)).toBeLessThan(10);
});
