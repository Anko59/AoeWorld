import { readFileSync } from "node:fs";
import { expect } from "@playwright/test";
import { test } from "../../server.js";

test.beforeEach(async ({ page }) => {
  await page.goto("/diagnostics.html");
});

test("a short pan removes offscreen soldiers before regrouping", async ({
  page,
}) => {
  const counts = await page.evaluate(async () => {
    const { initUnitGroups } = await import(
      "/navigation/landscape/groups.js" as string
    );
    const units = initUnitGroups();
    units.update(
      Array.from({ length: 100 }, () => [
        16, 120, 350, 1, 255, 16, 75, 350, 2, 255,
      ]).flat(),
      1,
      0,
    );
    return [70, 100, 70].map((offset) =>
      units
        .visible(
          ([x, y]: [number, number]) => [x - offset, y],
          1280,
          720,
          1 / 64,
          offset,
          0,
          1,
          true,
          false,
        )
        .map((g: { count: number }) => g.count),
    );
  });
  expect(counts).toEqual([[200], [100], [200]]);
});

test("only visible settlements can be clicked or claim a realm name", async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const { drawBases } = await import(
      "/navigation/landscape/bases.js" as string
    );
    const { createSpace } = await import(
      "/navigation/landscape/space.js" as string
    );
    const ctx = document.createElement("canvas").getContext("2d");
    if (!ctx) throw Error("Missing context");
    const base = (owner: number, x: number, size: number, tier: number) => ({
      owner,
      x,
      y: 300,
      size,
      tier,
      colour: 255,
      natives: new Map(),
    });
    const draw = (...bases: ReturnType<typeof base>[]) => {
      const space = createSpace();
      const hits = drawBases(
        ctx,
        bases,
        false,
        (p: number[]) => p,
        1280,
        720,
        1,
        space,
        new Map([
          [1, "West"],
          [2, "East"],
        ]),
        () => null,
        false,
      );
      return {
        targets: hits.map((hit: { base: { x: number } }) => hit.base.x),
        names: [...space.namedRealms],
      };
    };
    return {
      village: draw(base(1, -100, 4, 3)),
      town: draw(base(1, -100, 130, 0), base(1, 500, 100, 2)),
      mixed: draw(base(1, 450, 81, 0), base(2, 470, 220, 1)),
    };
  });
  expect.soft(result.village.targets).toEqual([]);
  expect.soft(result.town).toEqual({ targets: [500], names: [1] });
  expect.soft(result.mixed).toEqual({ targets: [470], names: [2] });
});

test("a displaced rally flag marks the exact destination", async ({ page }) => {
  await page.route("**/rally-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px" data-rally-point="4096000,4096000"></canvas>',
    }),
  );
  await page.goto("/rally-test");
  const result = await page.evaluate(async () => {
    const { initStrategic } = await import(
      "/navigation/strategic.js" as string
    );
    const board = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 1 },
    );
    board.settlements([1, 3994, 3998, 3998, 4002, 0, 0x4191f5, 1, -1, 1]);
    board.frame([8000, 8000, 4000, 4000, 1280, 720, 0.04, 1]);
    const canvas =
      document.querySelector<HTMLCanvasElement>("#strategic-scene");
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) throw Error("Missing strategic canvas");
    const { rallyFlagX, rallyFlagY } = canvas.dataset;
    return {
      distance: Math.hypot(Number(rallyFlagX) - 640, Number(rallyFlagY) - 360),
      anchor: Array.from(ctx.getImageData(640, 360, 1, 1).data),
    };
  });
  expect(result.distance).toBeGreaterThan(10);
  expect(result.anchor).toEqual([255, 217, 74, 255]);
});

test("a hostile lower rim matches the same edge inside a strip", async ({
  page,
}) => {
  const rims = await page.evaluate(async () => {
    const { initHoldings } = await import(
      "/navigation/landscape/holdings.js" as string
    );
    return [95, 96].map((end) => {
      const ctx = document.createElement("canvas").getContext("2d");
      if (!ctx) throw Error("Missing context");
      const land = initHoldings();
      land.update(
        Array.from({ length: 16 }, (_, i) => [
          100,
          end - 16 + i,
          200,
          0xff0000,
        ]).flat(),
        1,
      );
      land.draw(
        ctx,
        () => ctx.setTransform(1, 0, 0, 1, 0, 100 - end),
        1 / 32,
        true,
        1,
        1,
        new Map([[0, { hostile: true }]]),
      );
      return ctx.getImageData(150, 99, 1, 1).data[1];
    });
  });
  expect(rims[0]).toBeGreaterThan(60);
  expect(rims[1]).toEqual(rims[0]);
});

test("separate fishing grounds remain visible and close nodes sum", async ({
  page,
}) => {
  const counts = await page.evaluate(async () => {
    const { initResourceMarkers } = await import(
      "/navigation/landscape/resources.js" as string
    );
    const markers = initResourceMarkers(),
      project = (p: number[]) => p;
    const nodes = [200, 210, 300, 400, 500, 600, 700, 800].map((x) => ({
      kind: 4,
      world: [x, 300],
    }));
    markers.update(
      [1280, 720, 0, 0, 1280, 720],
      1,
      project,
      { disabled: true },
      nodes,
      1,
      1,
      0,
    );
    markers.drawFishingGrounds(
      document.createElement("canvas").getContext("2d"),
      project,
      1,
      1280,
      720,
    );
    return markers
      .rects()
      .map((r: { count: number }) => r.count)
      .sort();
  });
  expect(counts).toEqual([1, 1, 1, 1, 1, 1, 2]);
  expect(readFileSync("../docs/strategic-view.md", "utf8")).not.toMatch(
    /at most six fishing grounds/i,
  );
});

test("both owners colour a mixed worker ring", async ({ page }) => {
  const colours = await page.evaluate(async () => {
    const { initUnitGroups } = await import(
      "/navigation/landscape/groups.js" as string
    );
    const { drawUnits } = await import(
      "/navigation/landscape/units.js" as string
    );
    const { createSpace } = await import(
      "/navigation/landscape/space.js" as string
    );
    const units = initUnitGroups(),
      project = (p: number[]) => p;
    units.update(
      Array.from({ length: 19 }, (_, i) => [
        18,
        150,
        70,
        i < 10 ? 1 : 2,
        i < 10 ? 255 : 0xff0000,
      ]).flat(),
      1,
      0,
    );
    const groups = units.visible(project, 1280, 720, 1, 0, 0, 1, false, true);
    const ctx = document.createElement("canvas").getContext("2d");
    if (!ctx) throw Error("Missing context");
    const strokes: string[] = [];
    const stroke = ctx.stroke.bind(ctx);
    ctx.stroke = () => {
      if (ctx.getLineDash().length) strokes.push(String(ctx.strokeStyle));
      stroke();
    };
    drawUnits(ctx, groups, project, 1280, 720, 1, createSpace(), () => null);
    return { count: groups[0].count, strokes };
  });
  expect(colours).toEqual({ count: 19, strokes: ["#0000ff", "#ff0000"] });
});
