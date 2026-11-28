import { expect } from "@playwright/test";
import { isolatedTest as test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { foodBeforeScoutUpkeep } from "../fixtures/food.js";
import { centerVillage } from "../fixtures/resources.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("mixed queue clicks refund technology and waiting units in a running match", async ({
  page,
}) => {
  test.setTimeout(50_000);
  expect((await page.request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  await page.goto("/?play=1&skipIntro=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 20_000,
  });
  await centerVillage(page, true);

  const queue = page.locator("#production-queue");
  const villager = queue.getByRole("button", { name: "Cancel Villager" });
  const loom = queue.getByRole("button", { name: "Cancel Loom" });
  const gold = page.locator("#stockpile-gold");

  await page.locator("#train-villager").click();
  await page.locator("#research-loom").click();
  await page.locator("#train-villager").click();
  await page.locator("#train-villager").click();
  await expect(villager).toHaveCount(3);
  await expect(queue.getByRole("button").nth(1)).toHaveAccessibleName(
    "Cancel Loom",
  );
  await expect(queue.getByRole("progressbar")).toHaveAccessibleName(
    "Training Villager progress",
  );
  await expect.poll(() => foodBeforeScoutUpkeep(page)).toBe(50);
  await expect(gold).toHaveText("50");

  await villager.last().click({ modifiers: ["Shift"] });
  await expect(villager).toHaveCount(1);
  await expect(loom).toBeVisible();
  await expect.poll(() => foodBeforeScoutUpkeep(page)).toBe(150);
  await loom.click();
  await expect(loom).toHaveCount(0);
  await expect(gold).toHaveText("100");
  await villager.click();
  await expect(queue).toBeHidden();
  await expect.poll(() => foodBeforeScoutUpkeep(page)).toBe(200);
});
