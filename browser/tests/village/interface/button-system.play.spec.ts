import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { box, nativeMenu } from "../fixtures/native-menu.js";

test("HUD buttons share their frame and keep map controls outside the map", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await nativeMenu(page);
  const map = await box(page, "#minimap-map");
  for (const id of [
    "town-center",
    "recenter",
    "grid",
    "carry-indicators",
    "overview-toggle",
    "fullscreen",
    "minimap-zoom",
  ]) {
    const button = await box(page, `#${id}`);
    const centre = { x: map.x + map.width / 2, y: map.y + map.height / 2 };
    const dx = Math.max(
      button.x - centre.x,
      centre.x - button.x - button.width,
      0,
    );
    const dy = Math.max(
      button.y - centre.y,
      centre.y - button.y - button.height,
      0,
    );
    expect(dx / (map.width / 2) + dy / (map.height / 2)).toBeGreaterThanOrEqual(
      1,
    );
  }

  const zoom = page.locator("#minimap-zoom");
  const zoomBox = await box(page, "#minimap-zoom");
  await page.locator("#minimap-map").dispatchEvent("wheel", {
    deltaY: -Math.log(999.9) / 0.0015,
  });
  await expect(zoom).toHaveText("999.9×");
  expect(await box(page, "#minimap-zoom")).toEqual(zoomBox);
  await zoom.click();
  await expect(zoom).toHaveText("1×");

  const toggle = page.locator("#grid");
  const edge = () =>
    toggle.evaluate((node) => getComputedStyle(node).borderColor);
  const normal = await edge();
  await toggle.hover();
  await expect(page.getByRole("tooltip")).toHaveText("Grid (G)");
  expect(await edge()).not.toBe(normal);
  const hover = await edge();
  await page.mouse.down();
  expect(await edge()).not.toBe(hover);
  await page.mouse.up();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await page.mouse.move(640, 360);
  await expect(page.getByRole("tooltip")).toBeHidden();
  expect(await edge()).not.toBe(normal);

  const overview = page.locator("#overview-toggle");
  await overview.click();
  await expect(overview).toHaveAttribute("aria-expanded", "true");
  await page.getByRole("button", { name: "Close map overview" }).click();
  await expect(overview).toBeFocused();

  await page.locator("#menu-toggle").click();
  await expect(page.locator("#game-menu")).toBeVisible();
  for (const selector of [
    "#resume-game",
    "#pause-game",
    "#save-game",
    "#quit-game",
    "#reconnect",
  ]) {
    await expect(page.locator(selector)).toHaveCSS("border-style", "solid");
  }
  await page.keyboard.press("Tab");
  const pause = page.locator("#pause-game");
  await expect(pause).toBeFocused();
  await expect(pause).toHaveCSS("outline-width", "2px");
  await expect(page.getByRole("tooltip")).toHaveText(
    "Pause or resume the match (P)",
  );
  const options = page.getByRole("button", { name: "Settings" });
  await expect(options).toBeDisabled();
  await expect(options).toHaveCSS("cursor", "default");
  await page.keyboard.press("Escape");
  await expect(page.locator("#game-menu")).toBeHidden();
  await expect(page.locator("#menu-toggle")).toBeFocused();
});
