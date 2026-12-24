import { expect } from "@playwright/test";
import { test } from "../../server.js";

test.beforeEach(async ({ page }) => {
  await page.goto("/diagnostics.html");
});

test("settlements that meet share a symbol, and only drawn ones are clicked or named", async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const bases = await import("/navigation/landscape/bases.js" as string);
    const { groupItems } = await import(
      "/navigation/landscape/layout/group.js" as string
    );
    const { createSpace } = await import(
      "/navigation/landscape/space.js" as string
    );
    const ctx = document.createElement("canvas").getContext("2d");
    if (!ctx) throw Error("Missing context");
    const base = (owner: number, x: number, size: number, tier: number) => ({
      ...{ owner, x, y: 300, size, tier, markerTier: tier, colour: 255 },
      natives: new Map(),
    });
    const draw = (...places: ReturnType<typeof base>[]) => {
      const space = createSpace();
      const groups = groupItems(
        bases.baseItems(places, false),
        120,
        1,
        bases.baseRule,
      );
      const symbols = groups.map((group: { x: number; y: number }) => ({
        ...{ group, x: group.x, y: group.y, box: bases.baseBox(group) },
      }));
      const hits = bases.drawBases(ctx, symbols, () => null);
      const realms = new Map([
        [1, "West"],
        [2, "East"],
      ]);
      bases.nameBases(ctx, symbols, space, realms);
      return {
        targets: hits.map((hit: { base: { x: number } }) => hit.base.x),
        places: groups.map((group: { places: number }) => group.places),
        names: [...space.namedRealms],
      };
    };
    return {
      apart: draw(base(1, 300, 130, 0), base(1, 500, 100, 2)),
      mixed: draw(base(1, 450, 81, 0), base(2, 470, 220, 1)),
      village: draw(base(1, 450, 4, 3)),
    };
  });
  expect(result.apart).toEqual({
    ...{ targets: [500, 300], places: [1, 1], names: [1] },
  });
  expect(result.mixed).toEqual({ targets: [470], places: [2], names: [2] });
  expect(result.village).toEqual({ targets: [450], places: [1], names: [] });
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
      return Array.from(ctx.getImageData(150, 99, 1, 1).data);
    });
  });
  expect(rims[0]?.[0], "the rim wears the realm's red").toBeGreaterThan(120);
  expect(rims[1]).toEqual(rims[0]);
});
