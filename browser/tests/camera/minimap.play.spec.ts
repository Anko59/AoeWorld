import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";

// 64×64 raster: ocean in the west half, forest north-east, grass south-east.

test("blur releases held camera keys without stale impulse movement", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  await page.mouse.move(600, 300);
  await page.keyboard.down("ArrowRight");
  await page.evaluate(() => {
    window.dispatchEvent(new Event("blur"));
  });
  await page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
      ),
  );
  const camera = await page.locator("#world-position").innerText();
  await page.waitForTimeout(150);
  expect(await page.locator("#world-position").innerText()).toBe(camera);
  await page.keyboard.up("ArrowRight");
});
