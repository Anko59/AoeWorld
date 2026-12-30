import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { actors, select } from "../fixtures/actors.js";
import { menuFrames } from "../fixtures/menu-frames.js";
import { readable } from "../fixtures/text-boxes.js";

async function open(page: Page, scenario: string, at: string) {
  if ((await gameAssets(page)) !== "local AoE II pack")
    await menuFrames(page, "definitive");
  const reset = await page.request.post(`/maps/reset?scenario=${scenario}`);
  expect(reset.status()).toBe(204);
  await page.goto(`/?play=1&skipIntro=1#${at}`);
  await expect(page.locator("#connection")).toHaveText("connected");
}

async function appears(page: Page, kind: string) {
  await expect
    .poll(async () => (await actors(page)).map((actor) => actor.kind))
    .toContain(kind);
}

test("the Castle panel's texts neither overlap nor end in its edge", async ({
  page,
}) => {
  await open(page, "vassal-defense", "x=92&y=92&zoom=.8");
  await appears(page, "Castle");
  await select(page, "Castle");
  await expect(page.locator("#vassal-panel")).toBeVisible();
  await readable(page);
});

test("the Barracks panel's texts neither overlap nor are cut", async ({
  page,
}) => {
  await open(page, "feudal-economy", "x=124&y=128&zoom=.8");
  await appears(page, "Barracks");
  await select(page, "Barracks");
  await expect(page.locator("#building-panel")).toBeVisible();
  await readable(page);
});
