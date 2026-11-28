import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { centerVillage, freshHud } from "./fixtures/resources.js";
import { workerFixture } from "./fixtures/worker.js";
import { forceCanvas } from "../rendering/backends.js";
import { militaryAttack } from "./military/attack.js";

test("train an Archer and a Spearman, research Fletching and attack", async ({
  page,
  request,
}, info) => {
  await militaryAttack(page, request, info);
});

type Actor = { kind: string; x: number; y: number; hp: number };
async function actors(page: Page): Promise<Actor[]> {
  return JSON.parse(
    (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
  ) as Actor[];
}
async function select(page: Page, kind: string) {
  const actor = (await actors(page)).find((a) => a.kind === kind);
  if (!actor) throw new Error(`${kind} missing`);
  await page.mouse.click(actor.x, actor.y);
}

// The explicit server scenario starts rich in Dark Age with a Mill, Lumber
// Camp and Barracks. Its one-Hz game clock runs under the normal 20-Hz ticker.
// Commands, construction, age-up, costs and research are all authoritative.
test("reach Feudal, build a Blacksmith and research Double-Bit Axe", async ({
  page,
  request,
}, info) => {
  test.setTimeout(90_000);
  if (info.project.name === "canvas") await forceCanvas(page);
  expect(
    (await request.post("/maps/reset?scenario=feudal-economy")).status(),
  ).toBe(204);
  await gameAssets(page);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 30_000,
  });
  if (info.project.name === "canvas")
    await expect(page.locator("#playground")).toHaveAttribute(
      "data-renderer",
      "canvas2d",
    );
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-fog-disabled",
    "false",
  );
  await centerVillage(page);
  await select(page, "Villager");
  await page.locator("#build-menu").click();
  await expect(page.locator("#build-dock")).toBeEnabled();
  await expect(page.locator("#build-dock kbd")).toHaveText("T");
  const commands = page.locator("#command-grid button:visible");
  for (const command of await commands.all()) {
    const bounds = await command.boundingBox();
    if (!bounds) throw new Error("Visible build command has no bounds");
    expect(bounds.y + bounds.height).toBeLessThanOrEqual(704);
  }
  await expect(page.locator("#build-blacksmith")).toBeDisabled();
  await expect(page.locator("#build-blacksmith")).toHaveAttribute(
    "title",
    /requires Feudal Age/,
  );
  await page.keyboard.press("v");
  await expect(page.locator("#build-archery-range")).toBeVisible();
  await expect(page.locator("#build-archery-range")).toBeDisabled();
  await expect(page.locator("#build-palisade-gate")).toBeEnabled();
  await expect(page.locator("#build-archery-range kbd")).toHaveText("W");
  await page.keyboard.press("Escape");
  await select(page, "LumberCamp");
  await expect(page.locator("#research-double-bit-axe")).toBeVisible();
  await expect(page.locator("#research-double-bit-axe")).toBeDisabled();
  await expect(page.locator("#research-double-bit-axe")).toHaveAttribute(
    "title",
    /requires Feudal Age/,
  );
  await centerVillage(page, true);
  await page.locator("#research-feudal-age").click();
  await expect(page.locator("#age")).toContainText("Feudal Age", {
    timeout: 20_000,
  });
  await select(page, "Villager");
  await page.locator("#build-menu").click();
  await expect(page.locator("#build-blacksmith")).toBeEnabled();
  await page.keyboard.press("s"); // DE economic grid: Q, S = Blacksmith
  const scene = page.locator("#scene");
  await expect(scene).toHaveAttribute("data-order-mode", "build");
  // The east side of this scenario has room for the Blacksmith, clear of
  // the flock whose sprites can intercept clicks on a finished building.
  await page.mouse.move(850, 420);
  await freshHud(page);
  await expect(scene).toHaveAttribute("data-placement-valid", "true");
  await page.mouse.click(850, 420);
  await expect(scene).toHaveAttribute("data-order-mode", "");
  // The Blacksmith enters the actor list as a foundation. Wait until the
  // finished building has its own hit bounds and full HP.
  await expect
    .poll(
      async () => (await actors(page)).find((a) => a.kind === "Blacksmith")?.hp,
      { timeout: 20_000 },
    )
    .toBe(1800);
  await expect(scene).toHaveAttribute("data-view-painted", "true");
  await select(page, "Blacksmith");
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-kind",
    "Blacksmith",
  );
  await expect(page.locator("#building-status")).toContainText("Complete");
  await expect(page.locator("#building-hp")).toContainText("1800");
  await select(page, "LumberCamp");
  await expect(page.locator("#research-double-bit-axe")).toBeEnabled();
  const wood = Number(await page.locator("#stockpile-wood").textContent());
  await page.locator("#research-double-bit-axe").click();
  await expect(page.locator("#stockpile-wood")).toHaveText(String(wood - 50));
  await expect(page.locator("#production-label")).toContainText(
    "Double-Bit Axe",
  );
  await expect(page.locator("#production-label")).toHaveText("", {
    timeout: 10_000,
  });
  await expect(page.locator("#research-double-bit-axe")).toBeDisabled();
});

test("Feudal HUD preserves Militia identity and shows Wheelbarrow's thirteen-resource capacity", async ({
  page,
}, info) => {
  if (info.project.name === "canvas") await forceCanvas(page);
  await gameAssets(page);
  await workerFixture(page, true);
  await page.goto("/?play=1");
  await expect(page.locator("#age")).toContainText("Feudal Age");
  await expect
    .poll(async () => (await actors(page)).some((a) => a.kind === "Militia"))
    .toBe(true);
  await select(page, "Militia");
  await expect(page.locator("#selection-name")).toHaveText("Militia");
  const worker = (await actors(page)).find(
    (a) =>
      a.kind === "Villager" && a.x > 0 && a.x < 1280 && a.y > 54 && a.y < 512,
  );
  if (!worker) throw new Error("Visible loaded worker missing");
  await page.mouse.click(worker.x, worker.y);
  await expect(page.locator("#selection-load")).toContainText("13/13 wood");
  await select(page, "FishingShip");
  await expect(page.locator("#selection-name")).toHaveText("Fishing Ship");
  await expect(page.locator("#selection-load")).toContainText("15/15 food");
});
