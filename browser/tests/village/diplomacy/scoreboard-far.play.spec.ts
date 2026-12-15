import { expect } from "@playwright/test";
import { fallbackTest as test } from "../../rendering/backends.js";
import { gameAssets } from "../../game-assets.js";
import { freshHud } from "../fixtures/resources.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("the scoreboard opens in far view", async ({ page, request }) => {
  await gameAssets(page, true);
  expect(
    (await request.post("/maps/reset?scenario=diplomacy-conquest")).status(),
  ).toBe(204);
  await page.goto("/?play=1#x=115&y=104&zoom=.65");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  await freshHud(page);
  await page.evaluate(() => {
    location.hash = "x=115&y=104&zoom=.04";
  });
  await expect(page.locator("html")).toHaveAttribute(
    "data-lod",
    /^(markers|map)$/,
  );
  const scoreboard = page.locator("#scoreboard");
  await expect(scoreboard).toBeVisible();
  await page.getByText("Scoreboard", { exact: true }).click();
  await expect(scoreboard).toHaveJSProperty("open", true);
  await expect(
    scoreboard.getByRole("table", { name: "Player scores" }),
  ).toBeVisible();
  await expect(page.locator("#scoreboard-players")).toContainText("Lyon");
});
