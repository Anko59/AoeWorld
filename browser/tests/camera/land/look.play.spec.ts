import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { apart, landPage, luminance, type Land } from "./land-page.js";

test("visible snow keeps its relief and its rim", async ({ page }) => {
  await landPage(page);
  const { inner, rim } = await page.evaluate(async () => {
    const land = Reflect.get(window, "land") as Land;
    // Shades 8 to 15 from top to bottom; sight ends half way across.
    const snow = (_: number, y: number) => 6 | ((8 + (y >> 3)) << 4);
    await land.open({ fine: land.raster(64, snow) });
    land.fog((x) => (x >= 128 ? 2 : 1));
    await land.frames(2);
    const { data, width } = land.composed();
    const column = (x: number) =>
      Array.from({ length: 8 }, (_, step) => {
        const from = ((step * 64 + 32) * width + x) * 4;
        return Array.from(data.slice(from, from + 3));
      });
    return { inner: column(400), rim: column(257) };
  });
  const light = inner.map((colour) => luminance(colour));
  // Only the last step may have reached white.
  for (let at = 1; at < 8; at++) {
    const rise = (light[at] ?? NaN) - (light[at - 1] ?? NaN);
    if (at < 7) expect(rise, `to shade ${8 + at}`).toBeGreaterThan(0);
    else expect(rise).toBeGreaterThanOrEqual(0);
  }
  for (const [at, colour] of rim.entries()) {
    expect(apart(colour, inner[at] ?? [])).toBeGreaterThanOrEqual(6);
  }
});
