import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";

test.beforeEach(async ({ page, request }) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
});

test("blocked playback keeps a poster visible and skip stops all media", async ({
  page,
}) => {
  await page.addInitScript(() => {
    HTMLMediaElement.prototype.play = () =>
      Promise.reject(new DOMException("Playback blocked", "NotAllowedError"));
  });
  await page.goto("/");
  await expect(page.locator(".intro-shot")).toHaveCount(4);
  await expect(page.locator(".intro-shot").first()).toHaveAttribute(
    "data-playback",
    "fallback",
  );
  await expect(
    page.locator(".intro-shot").first().locator("img"),
  ).toBeVisible();
  await page.keyboard.press("Space");
  await expect(page.locator("#main-menu")).toBeVisible();
  expect(
    await page
      .locator(".intro-shot video")
      .evaluateAll((nodes) =>
        nodes.every((node) => (node as HTMLVideoElement).paused),
      ),
  ).toBe(true);
  await page.reload();
  await expect(page.locator("#main-menu")).toBeVisible();
  expect(
    await page
      .locator(".intro-shot video")
      .evaluateAll((nodes) => nodes.every((node) => !node.hasAttribute("src"))),
  ).toBe(true);
});
