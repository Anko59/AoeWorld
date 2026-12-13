import { expect } from "@playwright/test";
import type { PNG } from "pngjs";
import { test } from "../../../server.js";
import {
  contradicted,
  differing,
  landPage,
  layouts,
  shot,
  type Land,
} from "./land-page.js";

// Both tests draw one land, then the same land with every sample that lies
// wholly in unexplored cells replaced: a byte or a pixel that changes was read
// from under the fog. A third land, whose explored samples differ instead,
// proves that the comparison would notice. A sample that spans explored and
// unexplored cells, as in a coarse raster, counts as explored: what it shows of
// the land around an explored cell is not seen here.

for (const layout of layouts) {
  test(`the ${layout} minimap shows no pixel of the land under the fog`, async ({
    page,
  }) => {
    test.setTimeout(90_000);
    await landPage(page, layout);
    const draw = async (kind: "truth" | "under" | "over") => {
      await page.evaluate(async (kind) => {
        const land = Reflect.get(window, "land") as Land;
        const noise = (x: number, y: number, salt: number) => {
          const low = Math.imul(x + salt * 1009, 374761393);
          const mixed = low ^ Math.imul(y + 977, 668265263);
          const hash = Math.imul(mixed ^ (mixed >>> 13), 1274126177) >>> 8;
          return (hash % 14) | (((hash >>> 8) % 16) << 4);
        };
        const fog = (x: number, y: number) => {
          const r = Math.hypot(x - 128, y - 128);
          if (r < 40) return r < 18 ? 2 : 1;
          if (x % 23 === 5 && y % 19 === 7) return 2;
          return x === 60 || y === 190 || x - y === 70 ? 1 : 0;
        };
        const raster = land.raster(512, (x, y) => {
          const changed = fog(x >> 1, y >> 1) === 0 ? "under" : "over";
          return noise(x, y, kind === changed ? 2 : 1);
        });
        await land.open({ fine: raster });
        land.fog(fog);
        land.present(165, 128);
        await land.frames(3);
      }, kind);
      const whole = await shot(page);
      await page.evaluate(async () => {
        const land = Reflect.get(window, "land") as Land;
        land.wheel(5);
        await land.frames(3);
      });
      const close = await shot(page);
      return { whole: whole.image, close: close.image };
    };
    const thrice = async (kind: "truth" | "under" | "over") => {
      const captures = [await draw(kind), await draw(kind), await draw(kind)];
      return (zoom: "whole" | "close"): PNG[] =>
        captures.map((capture) => capture[zoom]);
    };
    const truth = await thrice("truth");
    const under = await thrice("under");
    const over = await thrice("over");
    for (const zoom of ["whole", "close"] as const) {
      // The same land twice: a stray pixel at most, or nothing can be compared.
      for (const scene of [truth, under, over]) {
        const [first, second] = scene(zoom);
        if (!first || !second) throw new Error(`${zoom}: no capture`);
        expect(differing(first, second), zoom).toBeLessThanOrEqual(4);
      }
      expect(contradicted(truth(zoom), over(zoom)), zoom).toBeGreaterThan(50);
      // Scaling blends neighbours: hidden land must not be among them.
      expect(contradicted(truth(zoom), under(zoom)), zoom).toBe(0);
    }
  });
}
