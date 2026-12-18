import { expect } from "@playwright/test";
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
