import { expect } from "@playwright/test";
import { isolatedTest as test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { militiaUpkeep, scoutUpkeep } from "../fixtures/food.js";

test("the food HUD shows the upkeep bill, deduction and shortage in a live match", async ({
  page,
  request,
}) => {
  test.setTimeout(65_000);
  await gameAssets(page, true);
  expect(
    (await request.post("/maps/reset?scenario=food-upkeep")).status(),
  ).toBe(204);
  await page.goto("/?play=1#x=128&y=134&zoom=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 30_000,
  });

  const upkeep = page.locator("#food-upkeep");
  const food = page.locator("#stockpile-food");
  const shortage = page.locator("#food-upkeep-shortage");
  const rate = scoutUpkeep + 30 * militiaUpkeep;
  const startingFood = 12;
  const drainMs = Math.ceil((startingFood * 60_000) / rate);
  await expect(upkeep).toHaveText(`−${rate}/min`);
  await expect(shortage).toBeHidden();
  await expect(page.locator("#wood-upkeep-shortage")).toBeHidden();
  const lasts = page.locator("#food-lasts");
  await expect(lasts).toHaveText("lasts under a minute");
  await expect(lasts).toBeVisible();
  await expect(food).toHaveText(String(startingFood));
  // A building past its free hour says on its card what it costs.
  const smith = await page.locator("#scene").evaluate((scene) => {
    const actors = JSON.parse(scene.getAttribute("data-actors") ?? "[]") as {
      kind: string;
      x: number;
      y: number;
    }[];
    return actors.find((actor) => actor.kind === "Blacksmith");
  });
  if (!smith) throw new Error("Blacksmith missing");
  await page.mouse.click(smith.x, smith.y);
  await expect(page.locator("#selection-load")).toHaveText(
    "Costs 3 wood a minute",
  );
  await page.getByRole("button", { name: "Resume game" }).click();
  await expect(food).toHaveText(/^(?:[1-9]|1[01])$/, { timeout: 8_000 });
  await expect(food).toHaveText("0", { timeout: drainMs + 4_000 });
  await expect(shortage).toBeVisible({ timeout: 4_000 });
  await expect(shortage).toHaveText("Army food shortage");
  await expect(lasts).toBeHidden();

  // The village is past its free hour and holds one wood more than upkeep leaves.
  await expect(page.locator("#wood-upkeep")).toHaveText(/^−[1-9]\d*\/min$/);
  await expect(page.locator("#wood-upkeep-shortage")).toBeVisible();
  // Both notices can be read at once.
  const above = await shortage.boundingBox();
  const below = await page.locator("#wood-upkeep-shortage").boundingBox();
  if (!above || !below) throw new Error("Shortage notice missing");
  expect(below.y).toBeGreaterThanOrEqual(above.y + above.height);
  await expect(page.locator("#stockpile-wood")).toHaveText("100");
});
