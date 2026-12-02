import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { freshHud } from "../fixtures/resources.js";
import { box, nativeMenu } from "../fixtures/native-menu.js";
test("the minimap map keeps filling the diamond rectangle at far zoom", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await page.setViewportSize({ width: 1920, height: 1080 });
  await nativeMenu(page);
  const close = await box(page, "#minimap-map");
  await page.evaluate(() => {
    location.hash = "x=8192.5&y=8192.5&zoom=.04";
  });
  await expect(page.locator("html")).toHaveAttribute(
    "data-lod",
    /^(map|markers)$/,
  );
  // The first far view plays the cockpit reveal, which slides #minimap up 12px
  // over 0.8s (reveal.css). It starts asynchronously after data-lod flips (the
  // identity digest is awaited first), so wait for it to be recorded as shown
  // and then finished; measuring mid-slide moved the map 2px off the frame.
  await page.waitForFunction(
    () => sessionStorage.getItem("aoeworld.cockpit-reveal") !== null,
  );
  await expect(page.locator("html")).not.toHaveAttribute(
    "data-cockpit-reveal",
    /.+/,
    { timeout: 15_000 },
  );
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          document.getElementById("minimap")?.getAnimations({ subtree: true })
            .length,
      ),
    )
    .toBe(0);
  const minimap = await box(page, "#minimap");
  const map = await box(page, "#minimap-map");
  const view = await box(page, "#minimap-view");
  const expected = { x: 50.5, y: 12, width: 346, height: 188 };
  expect(Math.abs(map.x - (minimap.x + expected.x))).toBeLessThan(1.2);
  expect(Math.abs(map.y - (minimap.y + expected.y))).toBeLessThan(1.2);
  expect(Math.abs(map.width - expected.width)).toBeLessThan(1.2);
  expect(Math.abs(map.height - expected.height)).toBeLessThan(1.2);
  // The far-zoom view layer covers the whole map rectangle, not a patch of it.
  for (const key of ["x", "y", "width", "height"] as const)
    expect(Math.abs(view[key] - map[key])).toBeLessThan(1.2);
  for (const key of ["width", "height"] as const)
    expect(Math.abs(map[key] - close[key])).toBeLessThan(1.2);
});

test("an enemy portrait uses the colour its sprites are rendered with", async ({
  page,
}) => {
  test.setTimeout(90_000);
  // Player 0 chooses red: the renderer swaps red and blue, so player 1 is blue.
  await page.addInitScript(() =>
    sessionStorage.setItem("aoeworld.player-colour", "red"),
  );
  await page.setViewportSize({ width: 1280, height: 900 });
  await nativeMenu(page, true);
  await freshHud(page);
  const actor = await page.locator("#scene").evaluate((el) =>
    (
      JSON.parse(el.getAttribute("data-actors") ?? "[]") as {
        id: number;
        x: number;
        y: number;
      }[]
    ).find((a) => a.id === 1),
  );
  if (!actor) throw new Error("No foreign villager");
  await page.mouse.click(actor.x, actor.y - 10);
  await expect(page.locator("#selection-owner")).toHaveText("Ashford");
  await expect(page.locator("#selection-portrait .art-icon")).toHaveAttribute(
    "style",
    /--tint:rgb\(65,145,245\)/,
  );
});

// Evidence with the owner's local pack: skipped on public CI where it is absent.

test("native minimap button groups fit at every HUD scale", async ({
  page,
}) => {
  await nativeMenu(page);
  for (const [width, height] of [
    [1280, 720],
    [1920, 1080],
    [1100, 700],
    [900, 600],
    [3840, 2160],
  ] as const) {
    await page.setViewportSize({ width, height });
    const minimap = await box(page, "#minimap");
    const tolerance = 1.2;
    // The four groups remain within the frame across native HUD scale steps.
    for (const id of [
      "town-center",
      "recenter",
      "overview-toggle",
      "grid",
      "carry-indicators",
      "fullscreen",
      "minimap-zoom",
    ]) {
      const rect = await box(page, `#${id}`);
      expect(rect.x).toBeGreaterThanOrEqual(minimap.x - tolerance);
      expect(rect.y).toBeGreaterThanOrEqual(minimap.y - tolerance);
      expect(rect.x + rect.width).toBeLessThanOrEqual(
        minimap.x + minimap.width + tolerance,
      );
      expect(rect.y + rect.height).toBeLessThanOrEqual(
        minimap.y + minimap.height + tolerance,
      );
    }
    const townCenter = await box(page, "#town-center");
    const recenter = await box(page, "#recenter");
    // Each group is a round socket: its buttons stack, sharing one column.
    expect(Math.abs(townCenter.x - recenter.x)).toBeLessThan(tolerance);
    expect(
      Math.abs(recenter.y - (townCenter.y + townCenter.height)),
    ).toBeLessThan(tolerance);
  }
});
