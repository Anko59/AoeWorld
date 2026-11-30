import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { centerVillage, freshHud } from "./fixtures/resources.js";
import { readFile } from "node:fs/promises";
import { captureUnits } from "./units/capture.js";

type Actor = {
  id: number;
  kind: string;
  x: number;
  y: number;
  hp: number;
  task: string;
};
const actors = async (page: Page): Promise<Actor[]> =>
  JSON.parse(
    (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
  ) as Actor[];

test("an owned sheep stops herding when Stop is pressed", async ({
  page,
  request,
}) => {
  test.setTimeout(120_000);
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  await page.goto("/?play=1#zoom=.45");
  // The native pack loads before the socket connects, as in the Militia test.
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await centerVillage(page);
  await freshHud(page);
  const neutral = (await actors(page)).find(
    (a) => a.kind === "Sheep" && a.hp > 0,
  );
  if (!neutral) throw new Error("Sheep missing from the authoritative HUD");
  const scout = await click(page, "Scout");
  await page.locator("#move-units").click();
  await page.mouse.click(neutral.x, neutral.y, { button: "right" });
  await expect
    .poll(async () => {
      const current = (await actors(page)).find((a) => a.id === scout.id);
      return current
        ? Math.hypot(current.x - neutral.x, current.y - neutral.y)
        : Infinity;
    })
    .toBeLessThan(3);
  const sheep = await click(page, "Sheep");
  await expect(page.locator("#selection-name")).toHaveText("Sheep");
  await expect(page.locator("#stop-units")).toBeVisible();
  const destination = { x: sheep.x + 180, y: sheep.y - 40 };
  await page.mouse.click(destination.x, destination.y, { button: "right" });
  await expect
    .poll(async () => {
      const current = (await actors(page)).find((a) => a.id === sheep.id);
      return current ? Math.hypot(current.x - sheep.x, current.y - sheep.y) : 0;
    })
    .toBeGreaterThan(3);
  await page.locator("#stop-units").click();
  await freshHud(page);
  await freshHud(page);
  const stopped = (await actors(page)).find((a) => a.id === sheep.id);
  if (!stopped) throw new Error("Selected sheep missing after Stop");
  for (let refresh = 0; refresh < 6; refresh++) await freshHud(page);
  const later = (await actors(page)).find((a) => a.id === sheep.id);
  expect(later && [later.x, later.y]).toEqual([stopped.x, stopped.y]);
  expect(
    Math.hypot(stopped.x - destination.x, stopped.y - destination.y),
  ).toBeGreaterThan(20);
});

test("a shepherd counts as a food villager from the order on", async ({
  page,
  request,
}) => {
  test.setTimeout(150_000);
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  await page.goto("/?play=1#zoom=.45");
  // The native pack loads before the socket connects, as in the Militia test.
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await centerVillage(page);
  await freshHud(page);
  await expect(page.locator("#workers-food")).toHaveText("0");
  await click(page, "Villager");
  await click(page, "Sheep", "right");
  // A shepherd is a food villager before any carcass is worked.
  await expect(page.locator("#workers-food")).toHaveText("1");
});

test("private native gameplay captures and prepares the units showcase", async ({
  page,
}) => {
  const config = await readFile("../.cache/units-capture.json", "utf8")
    .then((text) => JSON.parse(text) as { url: string })
    .catch(() => null);
  test.skip(!config, "Native gameplay capture was not requested");
  if (!config || config.url !== "http://127.0.0.1:18084/")
    throw new Error("Unexpected units capture origin");
  // Two complete village preparations surround the combat and corpse captures.
  test.setTimeout(600_000);
  await captureUnits(page, config.url);
});
async function click(
  page: Page,
  kind: string,
  button: "left" | "right" = "left",
) {
  await freshHud(page);
  const actor = (await actors(page)).find((a) => a.kind === kind && a.hp > 0);
  if (!actor) throw new Error(`${kind} missing from the authoritative HUD`);
  await page.mouse.click(actor.x, actor.y, { button });
  return actor;
}
