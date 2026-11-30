import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { forceWebGl } from "./backends.js";

test("saved views recall position and zoom without changing map layers", async ({
  page,
  request,
}) => {
  test.setTimeout(60_000);
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await forceWebGl(page);
  await gameAssets(page);
  await page.goto("/?play=1#x=110&y=128&zoom=.04");
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-renderer",
    "webgl2",
    { timeout: 30_000 },
  );
  await expect(page.locator("#connection")).toHaveText("connected");
  const camera = page.locator("#minimap");
  await expect(camera).toHaveAttribute("data-camera-x", "110");
  await page.keyboard.press("Control+F1");
  await page.evaluate(() => {
    location.hash = "x=180&y=160&zoom=.5";
  });
  await expect(camera).toHaveAttribute("data-zoom", "0.5");
  await page.keyboard.press("Shift+F1");
  await expect(camera).toHaveAttribute("data-camera-x", "110");
  await expect(camera).toHaveAttribute("data-camera-y", "128");
  await expect(camera).toHaveAttribute("data-zoom", "0.04");
  await expect(
    page.getByRole("button", { name: "Ownership F1", exact: true }),
  ).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Main base H", exact: true }).click();
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-kind",
    "TownCenter",
  );
  await expect(camera).toHaveAttribute("data-zoom", "0.04");
  // H moves the camera without changing the URL. Recalling an unchanged
  // fragment must still restore the saved camera, including its zoom.
  await page.keyboard.press("Shift+F1");
  await expect(camera).toHaveAttribute("data-camera-x", "110");
  await expect(camera).toHaveAttribute("data-camera-y", "128");
});
