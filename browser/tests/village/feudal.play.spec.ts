import { actors, select, selectBuilders } from "./fixtures/actors.js";
import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { centerVillage, freshHud } from "./fixtures/resources.js";
import { forceCanvas } from "../rendering/backends.js";
import { militaryAttack } from "./military/attack.js";

test("train an Archer and a Spearman, research Fletching and attack", async ({
  page,
  request,
}, info) => {
  await militaryAttack(page, request, info);
});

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
  await expect(page.locator("#research-double-bit-axe")).toBeHidden();
  await centerVillage(page, true);
  await page.locator("#research-feudal-age").click();
  await expect(page.locator("#age")).toContainText("Feudal Age", {
    timeout: 20_000,
  });
  await selectBuilders(page);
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
  // The Lumber Camp can research while the villagers build. Wait for the
  // foundation so the wood balance already includes the construction cost.
  await expect
    .poll(async () => (await actors(page)).some((a) => a.kind === "Blacksmith"))
    .toBe(true);
  await select(page, "LumberCamp");
  await expect(page.locator("#research-double-bit-axe")).toBeEnabled();
  const wood = Number(await page.locator("#stockpile-wood").textContent());
  // A short research can finish before a later read: record every label
  // text from the click on, then check the research was shown at all.
  await page.evaluate(() => {
    const label = document.getElementById("production-label");
    const seen: string[] = [];
    (window as unknown as { __labels: string[] }).__labels = seen;
    if (!label) return;
    new MutationObserver(() => seen.push(label.textContent ?? "")).observe(
      label,
      { childList: true, characterData: true, subtree: true },
    );
  });
  await page.locator("#research-double-bit-axe").click();
  await expect(page.locator("#stockpile-wood")).toHaveText(String(wood - 50));
  await expect
    .poll(() =>
      page.evaluate(() =>
        (window as unknown as { __labels: string[] }).__labels.some((text) =>
          text.includes("Double-Bit Axe"),
        ),
      ),
    )
    .toBe(true);
  await expect(page.locator("#production-label")).toHaveText("", {
    timeout: 10_000,
  });
  await expect(page.locator("#research-double-bit-axe")).toBeHidden();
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
});
