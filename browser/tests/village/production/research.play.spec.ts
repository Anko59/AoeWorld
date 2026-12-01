import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { openTab } from "../../rendering/fixtures/cockpit-tabs.js";
import { playerState, productionFixture } from "./fixture.js";

test("Loom explains its effect, cost and time in both research panels", async ({
  page,
}) => {
  await productionFixture(page, [{ id: 40, kind: 0, x: 8187, y: 8190 }]);
  await page.keyboard.press("h");
  const loom = page.locator("#research-loom");
  await expect(loom).toBeVisible();
  const detail = /Villagers: \+15 HP.*50 gold.*25 s/;
  await loom.hover();
  await expect(page.getByRole("tooltip")).toHaveText(detail);

  await page.evaluate(() => {
    location.hash = "x=8192.5&y=8192.5&zoom=.04";
  });
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
  await openTab(page, "research");
  const townCenter = page.getByRole("group", { name: "Town Center research" });
  const farLoom = townCenter.getByRole("button", { name: "Loom" });
  await farLoom.focus();
  await expect(page.getByRole("tooltip")).toHaveText(detail);
});

test("far research hides age and prerequisite locks and shows resource locks", async ({
  page,
}) => {
  const { update } = await productionFixture(page, [
    { id: 40, kind: 0, x: 8187, y: 8190 },
    { id: 41, kind: 2, x: 8188, y: 8196 },
    { id: 42, kind: 12, x: 8195, y: 8187 },
  ]);
  await page.evaluate(() => {
    location.hash = "x=8192.5&y=8192.5&zoom=.04";
  });
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
  await openTab(page, "research");
  const axe = page.getByRole("button", { name: "Double-Bit Axe" });
  const casting = page.getByRole("button", { name: "Iron Casting" });
  await expect(axe).toBeHidden();
  update(playerState(1, 2 ** 2));
  await expect(axe).toBeEnabled();
  update(playerState(2, 2 ** 2 + 2 ** 14));
  await expect(casting).toBeHidden();
  update(playerState(2, 2 ** 2 + 2 ** 9 + 2 ** 14, 4, 5, 0));
  await expect(casting).toBeVisible();
  await expect(casting).toBeDisabled();
});

test("the original DE pack resolves every research and unit portrait", async ({
  page,
  request,
}) => {
  const manifest = await request.get("/asset-pack/buildings/interface.json");
  test.skip(
    !manifest.ok(),
    "Requires the privately imported DE interface pack",
  );
  await page.goto("/?play=1&skipIntro=1");

  const icons = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const art = await import("/interface/ui-art.js");
    await art.artReady;
    const { rules } = (await (await fetch("/pkg/content.json")).json()) as {
      rules: number[];
    };
    const native = (html: string) => {
      const template = document.createElement("template");
      template.innerHTML = html;
      return template.content.querySelector(".original-icon image") !== null;
    };
    return {
      expected: [rules[2], rules[3]],
      actual: [art.techIds.length, art.trainingKinds.length],
      missingTechs: art.techIds.filter(
        (id: number) => !native(art.icon("technologies", id)),
      ),
      missingUnits: art.trainingKinds.filter(
        (kind: string) => !art.kindSprite(kind),
      ),
      fishTrap: native(art.entityIcon("FishTrap")),
    };
  });
  expect(icons.actual).toEqual(icons.expected);
  expect(icons.missingTechs).toEqual([]);
  expect(icons.missingUnits).toEqual([]);
  expect(icons.fishTrap).toBe(true);
});

test("mixed selection queue shows head progress and cancels the clicked entry", async ({
  page,
}) => {
  const center = {
    id: 40,
    kind: 0,
    x: 8187,
    y: 8190,
    progress: 125,
    production: [
      { id: 4, unit: 0 },
      { id: 9, tech: 0 },
      { id: 10, unit: 0 },
    ],
  };
  const { commands } = await productionFixture(page, [center]);
  await page.keyboard.press("h");
  const queue = page.locator("#production-queue");
  const items = queue.getByRole("button");
  await expect(items).toHaveCount(3);
  await expect(items.nth(0)).toHaveAccessibleName(/Cancel Villager/);
  await expect(items.nth(1)).toHaveAccessibleName(/Cancel Loom/);
  await expect(items.nth(2)).toHaveAccessibleName(/Cancel Villager/);
  await expect(queue.getByRole("progressbar")).toHaveJSProperty("value", 25);
  await expect(page.locator("#train-villager")).toBeEnabled();
  await items.nth(1).click();
  await expect
    .poll(() => commands.find((command) => command[0] === 6)?.slice(2))
    .toEqual([40, 9]);
  await items.nth(2).click({ modifiers: ["Shift"] });
  await expect
    .poll(() => commands.find((command) => command[0] === 14)?.slice(2))
    .toEqual([40, 10]);
});
