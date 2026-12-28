import { expect } from "@playwright/test";
import { isolatedTest as test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { openTab } from "../../rendering/fixtures/cockpit-tabs.js";
import { actors, select } from "../fixtures/actors.js";

// CI keeps this game's footage with the browser diagnostics.
test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("the Castle sells a moving King mark on both maps and in far view", async ({
  page,
  request,
}) => {
  test.setTimeout(75_000);
  await gameAssets(page, true);
  expect((await request.post("/maps/reset?scenario=spies")).status()).toBe(204);
  await page.goto("/?play=1&skipIntro=1#x=96&y=128&zoom=.75");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 30_000,
  });
  await expect
    .poll(async () => (await actors(page)).map((actor) => actor.kind))
    .toContain("Castle");
  await select(page, "Ranger");
  await expect(page.locator("#ranger-status")).toHaveAttribute(
    "title",
    /Spies 2\/2.*Lyon/,
  );
  await select(page, "Castle");
  const button = page.locator("#research-spies");
  await expect(button).toBeEnabled();
  await button.hover();
  const quote = page.getByRole("tooltip");
  const gold = quote.locator('.tt-cost .tt-item[title="gold"]');
  await expect(gold.locator('[data-stat="gold"]')).toBeVisible();
  await expect(gold.locator("b")).toHaveText("346");
  await expect(quote.locator(".tt-text")).toContainText(
    "Follow the Kings of Lyon for three minutes",
  );

  const mark = page.locator('#king-marks [data-king="1"]');
  const mini = page.locator('#minimap-kings [data-king="1"]');
  await expect(mark).toHaveCount(0);
  await page.getByRole("button", { name: "Resume game" }).click();
  await button.click();
  await expect(mini).toBeVisible();
  await expect(mark).toHaveText(/Lyon.*King/);
  await page.evaluate(() => {
    location.hash = "x=181&y=135&zoom=.45";
  });
  await expect(mark).toBeInViewport();
  const position = await mini.getAttribute("transform");
  await expect.poll(() => mini.getAttribute("transform")).not.toBe(position);
  await expect(button).toBeEnabled();

  await page.evaluate(() => {
    location.hash = "x=178&y=128&zoom=.04";
  });
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
  await expect(mark).toBeInViewport();
  await openTab(page, "research");
  const castle = page.getByRole("group", { name: "Castle research" });
  await castle.getByRole("button", { name: /Spies/ }).focus();
  await expect(page.getByRole("tooltip")).toContainText(/346 gold.*Lyon/);
});
