import { expect, type Page } from "@playwright/test";
import { fallbackTest as test } from "../../rendering/backends.js";
import { gameAssets } from "../../game-assets.js";
import { freshHud } from "../fixtures/resources.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

type Actor = { kind: string; x: number; y: number; owned: boolean };

async function actor(page: Page, kind: string): Promise<Actor> {
  const read = async () =>
    (
      JSON.parse(
        (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
      ) as Actor[]
    ).find((entry) => entry.kind === kind);
  await expect.poll(read).toBeDefined();
  const found = await read();
  if (!found) throw new Error(`${kind} left the view`);
  return found;
}

test("a Monk collects a relic and a Monastery starts paying gold", async ({
  page,
  request,
}) => {
  await gameAssets(page, true);
  expect((await request.post("/maps/reset?scenario=relics")).ok()).toBe(true);
  await page.goto("/?play=1#x=66&y=66&zoom=.8");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  await freshHud(page);
  const marker = page.locator("#minimap-relics circle");
  await expect(marker).toHaveCount(1);
  await expect(marker).toHaveAttribute("r", "1");
  const diameter = async () =>
    marker.evaluate((el) => {
      const rect = el.getBoundingClientRect();
      return Math.max(rect.width, rect.height);
    });
  const beforeDiameter = await diameter();
  const minimapBox = await page.locator("#minimap-map").boundingBox();
  if (!minimapBox) throw new Error("Minimap missing");
  await page.mouse.move(
    minimapBox.x + minimapBox.width / 2,
    minimapBox.y + minimapBox.height / 2,
  );
  await page.mouse.wheel(0, -900);
  await expect
    .poll(async () =>
      Number(await page.locator("#minimap").getAttribute("data-minimap-zoom")),
    )
    .toBeGreaterThan(2);
  await expect(marker).toHaveCount(1);
  await expect.poll(diameter).toBeLessThanOrEqual(4);
  await expect.poll(diameter).toBeLessThanOrEqual(beforeDiameter + 1.5);
  const gold = page.locator("#stockpile-gold");
  const before = Number((await gold.textContent())?.replaceAll(",", ""));
  const relic = await actor(page, "Relic");
  await page.mouse.click(relic.x, relic.y);
  await expect(page.locator("#selection-name")).toHaveText("Relic");

  const scene = page.locator("#scene");
  const armBarracks = async () => {
    const builder = await actor(page, "Villager");
    await page.mouse.click(builder.x, builder.y);
    await expect(page.locator("#selection-name")).toHaveText("Villager");
    await page.locator("#build-military-menu").click();
    await page.locator("#build-barracks").click();
    await expect(scene).toHaveAttribute("data-order-mode", "build");
    await page.mouse.move(relic.x, relic.y);
  };
  await armBarracks();
  await expect(scene).toHaveAttribute("data-placement-valid", "false");
  await page.mouse.click(relic.x, relic.y);
  await expect(page.locator("#stockpile-wood")).toHaveText("175");
  await page.keyboard.press("Escape");

  const monk = await actor(page, "Monk");
  await page.mouse.click(monk.x, monk.y);
  await page.mouse.move(relic.x, relic.y);
  await expect(scene).toHaveAttribute("data-command-cursor", "relic-pickup");
  await page.mouse.click(relic.x, relic.y, { button: "right" });
  await expect(page.locator("#relic-status")).toHaveText("Carrying a relic");
  await expect(
    page.locator('#carried-loads [title="Carrying a relic"]'),
  ).toBeVisible();
  await expect(page.locator("#minimap-relics circle")).toHaveCount(0);
  await expect(gold).toHaveText(String(before));

  const monastery = await actor(page, "Monastery");
  await page.mouse.move(monastery.x, monastery.y);
  await expect(scene).toHaveAttribute("data-command-cursor", "relic-drop");
  await page.mouse.click(monastery.x, monastery.y, { button: "right" });
  await expect(page.locator("#relic-status")).toBeHidden();
  await page.mouse.click(monastery.x, monastery.y);
  await expect(page.locator("#relic-status")).toHaveText("1 relic stored");
  await expect
    .poll(async () => Number((await gold.textContent())?.replaceAll(",", "")))
    .toBeGreaterThan(before);

  await armBarracks();
  await expect(scene).toHaveAttribute("data-placement-valid", "true");
});
