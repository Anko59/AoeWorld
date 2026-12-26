import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { forceWebGl } from "./backends.js";

test("real server cockpit counts own soldiers and follows authoritative stock and population", async ({
  page,
  request,
}) => {
  test.setTimeout(60_000);
  expect(
    (await request.post("/maps/reset?scenario=general-army")).status(),
  ).toBe(204);
  await forceWebGl(page);
  await gameAssets(page);
  await page.goto("/?play=1#x=110&y=128&zoom=.04");
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-renderer",
    "webgl2",
    { timeout: 30_000 },
  );
  await expect(page.locator("#connection")).toHaveText("connected");
  const panel = page.locator("#strategic-cockpit");
  await expect(panel).toBeVisible();
  await expect(panel).toContainText("Land held");
  await expect(panel.locator("[data-land]")).toHaveText(
    /[1-9][\d,]* tiles · [\d.]+% of map/,
  );
  const map = page.locator("#strategic-scene");
  await expect
    .poll(async () => Number(await map.getAttribute("data-holding-runs")))
    .toBeGreaterThan(0);
  await page.keyboard.press("F1");
  await expect(map).toHaveAttribute("data-holding-runs", "0");
  await page.keyboard.press("F1");
  // The scenario also contains five enemy Militia. They must never enter this census.
  await expect(panel).toContainText("Militia: 4");
  await expect(panel).toContainText("Archer: 4");
  await expect(panel).toContainText("Knight: 2");
  await page.evaluate(() => {
    location.hash = "x=110&y=128&zoom=.5";
  });
  await expect(panel).toBeHidden();
});

test("cockpit reports real deliveries and owned army types, and clears on reset", async ({
  page,
}) => {
  await page.route("**/cockpit-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/cockpit-test");
  await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { initStrategic } = await import("/navigation/strategic.js");
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    (window as unknown as { cockpitTest: unknown }).cockpitTest = strategic;
    // Stock, population, actual credited deliveries in recent buckets, held
    // area and map share, then the fixed authoritative census. No stock-delta estimate.
    // The authoritative census also includes soldiers not in the map stream,
    // such as transport passengers. Map actors must not reconstruct it.
    // One entry for every unit code, built in or from the game data.
    // @ts-expect-error Served browser module.
    const { unitCodes } = await import("/interface/menu/catalog.js");
    const census = new Uint32Array(unitCodes);
    census[1] = 2;
    census[2] = 5;
    strategic.cockpit(
      [120, 240, 80, 40, 12, 20, 9, 17, 0, 3, 32, 125_000, 1],
      census,
    );
    strategic.holdings([20, 20, 40, 0x4080ff, 20, 21, 40, 0x4080ff]);
    strategic.frame([256, 256, 128, 128, 1280, 720, 0.04, 1]);
  });
  const panel = page.locator("#strategic-cockpit");
  await expect(panel).toBeVisible();
  await expect(panel).toContainText("32 tiles");
  await expect(panel).toContainText("Land held");
  await expect(panel).toContainText("12.50% of map");
  await expect(page.locator("#strategic-scene")).toHaveAttribute(
    "data-holding-runs",
    "2",
  );
  await expect(panel).toContainText("Scout Cavalry: 2");
  await expect(panel).toContainText("Militia: 5");
  await expect(panel).toContainText("Army · 7");
  await expect(panel.locator(".art-icon")).not.toHaveCount(0);
  await page.evaluate(() => {
    const s = (
      window as unknown as { cockpitTest: { reset(): void; present(): void } }
    ).cockpitTest;
    s.reset();
    s.present();
  });
  await expect(panel).toBeHidden();
  await expect(panel).not.toContainText("240");
});
