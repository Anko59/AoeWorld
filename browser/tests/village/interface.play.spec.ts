import { expect, type Page } from "@playwright/test";
import { isolatedTest as test } from "../../server.js";
import { forceCanvas } from "../rendering/backends.js";
import { gameAssets } from "../game-assets.js";
import { foodBeforeScoutUpkeep, scoutUpkeep } from "./fixtures/food.js";
import { centerVillage } from "./fixtures/resources.js";

test.use({ video: "on" });

type Actor = { id: number; kind: string; x: number; y: number };
async function actors(page: Page): Promise<Actor[]> {
  return JSON.parse(
    (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
  ) as Actor[];
}
async function clickActor(page: Page, kind: string) {
  await expect
    .poll(async () => (await actors(page)).some((a) => a.kind === kind))
    .toBe(true);
  const actor = (await actors(page)).find((a) => a.kind === kind);
  const bounds = await page.locator("#scene").boundingBox();
  if (!actor || !bounds) throw new Error("Actor or canvas missing");
  await page.mouse.click(bounds.x + actor.x, bounds.y + actor.y);
}
async function start(page: Page) {
  expect((await page.request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page, true);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 30_000,
  });
  await expect(page.locator("#population")).toHaveText("4/5");
  await centerVillage(page);
}

test("server stockpile and population; Q queues and cancels a villager", async ({
  page,
}) => {
  test.setTimeout(55_000);
  await start(page);
  for (const [resource, amount] of [
    ["wood", 200],
    ["gold", 100],
    ["stone", 200],
  ] as const) {
    await expect(page.locator(`#stockpile-${resource}`)).toHaveText(
      String(amount),
    );
  }
  await expect(page.locator("#food-upkeep")).toHaveText(`−${scoutUpkeep}/min`);
  await expect.poll(() => foodBeforeScoutUpkeep(page)).toBe(200);
  await expect(page.locator("#population")).toHaveText("4/5");
  await clickActor(page, "TownCenter");
  await expect(page.locator("#selection-name")).toHaveText("Town Center");
  await expect(
    page.getByRole("button", { name: /Train Villager/ }),
  ).toContainText("50");
  await page.evaluate(() => {
    const input = document.createElement("input");
    input.id = "command-text-input";
    document.body.append(input);
    input.focus();
  });
  await page.keyboard.press("q");
  await expect.poll(() => foodBeforeScoutUpkeep(page)).toBe(200);
  await page.evaluate(() =>
    document.getElementById("command-text-input")?.remove(),
  );
  await page.locator("#grid").focus();
  await page.keyboard.press("q");
  await expect.poll(() => foodBeforeScoutUpkeep(page)).toBe(150);
  await expect(page.locator("#production-progress")).toBeVisible();
  await page
    .getByRole("button", { name: "Cancel Villager", exact: true })
    .click();
  await expect.poll(() => foodBeforeScoutUpkeep(page)).toBe(200);
  await expect(page.locator("#production-progress")).toBeHidden();
});

test("Canvas replacement keeps village selection, drag feedback and training controls", async ({
  page,
}) => {
  await forceCanvas(page);
  await start(page);
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-renderer",
    "canvas2d",
  );
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-village-art",
    "markers",
  );
  await page.mouse.move(300, 220);
  await page.mouse.down();
  await page.mouse.move(420, 280, { steps: 3 });
  await expect(page.locator("#drag-box")).toBeVisible();
  await page.mouse.up();
  await expect(page.locator("#drag-box")).toBeHidden();
  await clickActor(page, "Villager");
  await expect(page.locator("#selection-name")).toHaveText("Villager");
  await page.keyboard.press("q");
  await page.keyboard.press("q");
  await page.mouse.move(960, 340);
  const scene = page.locator("#scene");
  await expect(scene).toHaveAttribute("data-order-mode", "build");
  await expect(scene).toHaveAttribute("data-placement-count", "1");
  await page.keyboard.press("Escape");
  await expect(scene).toHaveAttribute("data-order-mode", "");
  await clickActor(page, "TownCenter");
  await page.getByRole("button", { name: /Train Villager/ }).click();
  await expect.poll(() => foodBeforeScoutUpkeep(page)).toBe(150);
  await page
    .getByRole("button", { name: "Cancel Villager", exact: true })
    .click();
  await expect.poll(() => foodBeforeScoutUpkeep(page)).toBe(200);
});
