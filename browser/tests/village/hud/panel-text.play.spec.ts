import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { actors, select } from "../fixtures/actors.js";
import { freshHud } from "../fixtures/resources.js";
import { textFaults } from "../fixtures/text-boxes.js";

async function open(page: Page, scenario: string, at: string) {
  await gameAssets(page, true);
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

// The map has two Town Centers; only the one near the middle is in view.
async function ownTown(page: Page) {
  const view = page.viewportSize() ?? { width: 1280, height: 720 };
  const away = (a: { x: number; y: number }) =>
    Math.hypot(a.x - view.width / 2, a.y - view.height / 2);
  const towns = (await actors(page)).filter((a) => a.kind === "TownCenter");
  const [town] = towns.sort((a, b) => away(a) - away(b));
  if (!town) throw new Error("Missing Town Center");
  return town;
}

async function readable(page: Page) {
  for (const width of [1920, 1280]) {
    await page.setViewportSize({ width, height: (width * 9) / 16 });
    await expect.poll(() => page.evaluate(textFaults)).toEqual([]);
  }
  await page.setViewportSize({ width: 1920, height: 1080 });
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

test("a Steward's Town Center panel texts neither overlap nor are cut", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await open(page, "steward-economy", "x=141&y=136&zoom=.5");
  await freshHud(page);
  await appears(page, "TownCenter");
  const first = await ownTown(page);
  await page.mouse.click(first.x, first.y);
  await page.locator("#train-steward").click();
  const steward = async () =>
    (await actors(page)).find((a) => a.kind === "Steward");
  await expect.poll(steward, { timeout: 35_000 }).toBeDefined();
  await select(page, "Steward");
  await page.locator("#garrison").click();
  const town = await ownTown(page);
  await page.mouse.click(town.x, town.y, { button: "right" });
  await page.mouse.click(town.x, town.y);
  await expect.poll(steward, { timeout: 20_000 }).toBeUndefined();
  await expect(page.locator("#steward-controls")).toBeVisible();
  await readable(page);
});
