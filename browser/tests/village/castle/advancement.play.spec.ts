import { actors, select } from "../fixtures/actors.js";
import { expect } from "@playwright/test";
import { isolatedTest as test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { centerVillage } from "../fixtures/resources.js";

test("Castle Age unlocks native build commands, knights and tier two research", async ({
  page,
  request,
}) => {
  test.setTimeout(120_000);
  expect(
    (await request.post("/maps/reset?scenario=feudal-military")).status(),
  ).toBe(204);
  await gameAssets(page);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 30_000,
  });
  await centerVillage(page, true);
  await expect(page.locator("#research-castle-age")).toBeEnabled();
  await select(page, "Stable");
  await expect(page.locator("#train-knight")).toBeDisabled();
  await expect(page.locator("#train-knight")).toHaveAttribute(
    "title",
    /requires Castle Age/,
  );
  await centerVillage(page, true);
  const food = Number(await page.locator("#stockpile-food").textContent());
  const gold = Number(await page.locator("#stockpile-gold").textContent());
  await page.locator("#research-castle-age").click();
  // The price leaves gold exactly. Food also pays the army's upkeep (one food
  // at a time, scaled by each soldier's price), so it falls by 800 plus at
  // most the HUD's per-minute bill: seconds pass here, not a game minute.
  await expect(page.locator("#stockpile-gold")).toHaveText(String(gold - 200));
  const bill = Number(
    /\d+/.exec((await page.locator("#food-upkeep").textContent()) ?? "")?.[0],
  );
  expect(bill).toBeGreaterThan(0);
  await expect
    .poll(
      async () =>
        food - Number(await page.locator("#stockpile-food").textContent()),
    )
    .toBeGreaterThanOrEqual(800);
  expect(
    food - Number(await page.locator("#stockpile-food").textContent()),
  ).toBeLessThanOrEqual(800 + bill);
  await expect(page.locator("#age")).toContainText("Castle Age", {
    timeout: 50_000,
  });
  await select(page, "Stable");
  await expect(page.locator("#train-knight")).toBeEnabled();
  await page.locator("#train-knight").click();
  await select(page, "Blacksmith");
  await expect(page.locator("#research-iron-casting")).toBeHidden();
  await page.locator("#research-forging").click();
  await expect
    .poll(async () => (await actors(page)).some((a) => a.kind === "Knight"), {
      timeout: 15_000,
      intervals: [250, 500, 1000],
    })
    .toBe(true);
  await select(page, "Knight");
  await expect(page.locator("#selection-name")).toHaveText("Knight");
  await select(page, "Blacksmith");
  await expect(page.locator("#research-iron-casting")).toBeEnabled({
    timeout: 20_000,
  });
  await select(page, "Villager");
  await page.locator("#build-menu").click();
  await expect(page.locator("#build-monastery")).toBeEnabled();
  await expect(page.locator("#build-university")).toBeEnabled();
  await page.keyboard.press("v");
  await expect(page.locator("#build-castle")).toBeEnabled();
  await expect(page.locator("#build-siege-workshop")).toBeEnabled();
});
