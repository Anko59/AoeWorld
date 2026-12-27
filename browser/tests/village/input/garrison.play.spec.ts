import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { actors } from "../fixtures/actors.js";
import { centerVillage } from "../fixtures/resources.js";

test("the Town Bell shelters nearby villagers and rings again to release them", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page, true);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await centerVillage(page, true);
  await expect(page.locator("#selection-name")).toHaveText("Town Center");
  const bell = page.getByRole("button", { name: "Town Bell", exact: true });
  const backToWork = page.getByRole("button", {
    name: "Back to Work",
    exact: true,
  });
  await expect(backToWork).toBeDisabled();
  await bell.click();
  await expect(page.locator("#garrison-count")).toHaveText("4 / 15", {
    timeout: 20_000,
  });
  await expect(backToWork).toBeEnabled();
  await bell.click();
  await expect(page.locator("#garrison-count")).toHaveText("1 / 15");
  await expect(backToWork).toBeDisabled();
  await bell.click();
  await expect(page.locator("#garrison-count")).toHaveText("4 / 15", {
    timeout: 20_000,
  });
  await backToWork.click();
  await expect(page.locator("#garrison-count")).toHaveText("1 / 15");
});

test("the King leaves only by name and can choose his capital again", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page, true);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await centerVillage(page, true);
  const capital = page.locator("#selection-task");
  await expect(capital).toHaveText("Capital · King seated");
  await expect(page.locator("#delete-units")).toBeHidden();
  await expect(page.locator("#ungarrison")).toBeDisabled();
  await page.locator("#move-king").click();
  const outside = async () =>
    (await actors(page)).find((actor) => actor.kind === "King" && actor.owned);
  await expect.poll(outside).toBeDefined();
  const king = await outside();
  const home = (await actors(page)).find(
    (actor) => actor.kind === "TownCenter",
  );
  if (!king || !home) throw new Error("Missing King or capital");
  await page.mouse.click(king.x, king.y);
  await expect(page.locator("#selection-name")).toHaveText("King");
  await expect(capital).toContainText("Exile in");
  await expect(page.locator("#delete-units")).toBeHidden();
  await page.locator("#garrison").click();
  await page.mouse.click(home.x, home.y, { button: "right" });
  await expect.poll(outside).toBeUndefined();
  await centerVillage(page, true);
  await expect(capital).toHaveText("Capital · King seated");
});
