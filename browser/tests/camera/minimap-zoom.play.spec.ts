import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";

test("minimap wheel zoom follows the camera, drag pans the map, click still jumps", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  const panel = page.locator("#minimap");
  const map = page.locator("#minimap-map");
  await expect(page.locator("#minimap-entities rect").first()).toBeAttached();
  await page.getByRole("button", { name: "Center on primary unit" }).click();
  await expect(panel).toHaveAttribute("data-camera-x", "8192.5");
  const before = await panel.getAttribute("data-camera-x");
  const bounds = await map.boundingBox();
  if (!bounds) throw new Error("Minimap missing");
  const x = bounds.x + bounds.width / 2,
    y = bounds.y + bounds.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.wheel(0, -900);
  await expect
    .poll(async () => Number(await panel.getAttribute("data-minimap-zoom")))
    .toBeGreaterThan(1);
  await expect(page.locator("#minimap-zoom")).toContainText("×");
  expect(await panel.getAttribute("data-camera-x")).toBe(before);
  const transform = await page
    .locator("#minimap-view")
    .getAttribute("transform");
  await page.mouse.down();
  await page.mouse.move(x + 20, y + 10, { steps: 5 });
  await page.mouse.up();
  await expect(page.locator("#minimap-view")).not.toHaveAttribute(
    "transform",
    transform ?? "",
  );
  expect(await panel.getAttribute("data-camera-x")).toBe(before);
  await page.mouse.click(x + 12, y);
  await expect(panel).not.toHaveAttribute("data-camera-x", before ?? "");
  // Zoom and pan reuse the terrain image, with no detail requests or raster redraw.
  await page.mouse.wheel(0, 10000);
  await expect(panel).toHaveAttribute("data-minimap-zoom", "1");
});
