import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { playerState, productionFixture } from "../production/fixture.js";
import { gameAssets } from "../../game-assets.js";
import { fiveVillagerFixture } from "../fixtures/village.js";
import { monitorCommands } from "../fixtures/menu-shortcuts.js";
import { freshHud } from "../fixtures/resources.js";
import {
  building,
  inputFixture,
  screen,
  selectWorker,
} from "../input/fixture.js";

const cell = (page: import("@playwright/test").Page, slot: number) =>
  page.locator("#command-grid").locator(":scope > *").nth(slot);

test("villager build pages pin DE cells and use V and B to navigate", async ({
  page,
}) => {
  await inputFixture(page, "webgl2", []);
  await selectWorker(page);
  await expect(cell(page, 0)).toHaveAttribute("id", "build-menu");
  await expect(cell(page, 1)).toHaveAttribute("id", "build-military-menu");
  await expect(cell(page, 9)).toHaveAttribute("id", "stop-units");
  await page.keyboard.press("q");
  await expect(cell(page, 0)).toHaveAttribute("id", "build-house");
  await expect(cell(page, 5)).toHaveAttribute("id", "build-farm");
  await expect(cell(page, 10)).toHaveAttribute("id", "build-town-center");
  await page.keyboard.press("v");
  await expect(cell(page, 3)).toHaveAttribute("id", "build-siege-workshop");
  await expect(cell(page, 7)).toHaveAttribute("id", "build-stone-wall");
  await expect(cell(page, 10)).toHaveAttribute("id", "build-stone-gate");
  await page.keyboard.press("b");
  await expect(cell(page, 0)).toHaveAttribute("id", "build-menu");
});

const unitClasses = [
  [0, "Villager"],
  [1, "Scout Cavalry"],
  [2, "Militia"],
  [4, "Archer"],
  [5, "Skirmisher"],
  [6, "Spearman"],
  [12, "Knight"],
  [14, "Monk"],
  [15, "Mangonel"],
  [16, "Battering Ram"],
  [22, "Vassal"],
  [23, "General"],
  [34, "Steward"],
  [35, "Trade Cart"],
  [36, "Trade Cog"],
  [3, "Fishing Ship"],
  [20, "Transport Ship"],
  [21, "War Galley"],
  [17, "Galley"],
  [18, "Fire Ship"],
  [19, "Demolition Ship"],
  [48, "Cavalry Archer"],
  [50, "Camel Rider"],
  [52, "Scorpion"],
  [54, "Hand Cannoneer"],
  [56, "Trebuchet"],
  [57, "Trebuchet (unpacked)"],
  [58, "Petard"],
] as const;

for (const [group, start, end] of [
  ["land and siege troops", 0, 10],
  ["managers and ships", 10, 21],
  ["late-game land units", 21, unitClasses.length],
] as const) {
  test(`${group} select their own card and route displayed keyboard orders`, async ({
    page,
  }) => {
    test.setTimeout(180_000);
    const ownedUnits = unitClasses
      .map(([kind, name], index) => ({
        id: index + 100,
        x: 8173.5 + 5 * (index % 7),
        y: 8173.5 + 5 * Math.floor(index / 7),
        kind,
        name,
      }))
      .slice(start, end);
    await inputFixture(page, "webgl2", [], false, 0, undefined, { ownedUnits });
    const scene = page.locator("#scene");
    const checkShortcuts = await monitorCommands(page);
    for (const { id, x, y, name } of ownedUnits) {
      await page.evaluate(
        ([x, y]) => {
          location.hash = `x=${x}&y=${y}&zoom=.8`;
        },
        [x, y],
      );
      await expect(page.locator("#minimap")).toHaveAttribute(
        "data-camera-x",
        String(x),
      );
      await freshHud(page);
      const target = await scene.evaluate((node, id) => {
        const actors = JSON.parse(node.getAttribute("data-actors") ?? "[]") as {
          id: number;
          x: number;
          y: number;
        }[];
        return actors.find((actor) => actor.id === id);
      }, id);
      if (!target) throw new Error(`Unit missing: ${name}`);
      await page.mouse.click(target.x, target.y);
      await expect(page.locator("#selection-name")).toHaveText(name);
      await expect(page.locator("#selection")).toHaveAttribute(
        "data-type",
        "unit",
      );
      const move = page.locator("#move-units");
      const key = await move.getAttribute("aria-keyshortcuts");
      if (!key) throw new Error("Move shortcut missing");
      await scene.focus();
      await page.keyboard.press(key.toLowerCase());
      await expect(scene).toHaveAttribute("data-order-mode", "move");
      await page.keyboard.press("g");
      await expect(scene).toHaveAttribute("data-order-mode", "");
      await checkShortcuts(name);
      if (name === "Villager") {
        for (const [key, group] of [
          ["q", "Economic buildings"],
          ["w", "Military buildings"],
        ] as const) {
          await scene.focus();
          await page.keyboard.press(key);
          await expect(page.locator("#command-context")).toHaveText(group);
          await checkShortcuts(group);
          await scene.focus();
          await page.keyboard.press("Escape");
          await expect(page.locator("#command-context")).toHaveText("Villager");
        }
      }
      await scene.focus();
      await page.keyboard.press("Escape");
    }
  });
}

for (const [kind, name, wire] of [
  ["LightCavalry", "Light Cavalry", 13],
  ["Galleon", "Galleon", 41],
  ["BombardCannon", "Bombard Cannon", 55],
] as const) {
  test(`${name} selects the right portrait and exposes combat orders`, async ({
    page,
  }) => {
    test.setTimeout(90_000);
    await gameAssets(page);
    await fiveVillagerFixture(page, undefined, () => 0, false, true, wire);
    await page.goto("/?play=1");
    await expect(page.locator("#connection")).toHaveText("connected");
    const scene = page.locator("#scene");
    await expect(scene).toHaveAttribute("data-actors", /"owned":true/);
    const actor = await scene.evaluate((element) => {
      const actors = JSON.parse(
        element.getAttribute("data-actors") ?? "[]",
      ) as { id: number; x: number; y: number }[];
      return actors.find(({ id }) => id === 2);
    });
    if (!actor) throw new Error("Unit missing");
    await page.mouse.click(actor.x, actor.y);
    await expect(page.locator("#selection")).toHaveAttribute("data-kind", kind);
    await expect(page.locator("#selection-name")).toHaveText(name);
    await expect(
      page.locator("#selection-portrait .art-icon"),
    ).not.toHaveAttribute("data-ui-id", "-1");
    await expect(page.locator("#attack-move-units")).toBeEnabled();
    await page.keyboard.press("r");
    await expect(scene).toHaveAttribute("data-order-mode", "attack-move");
    await page.keyboard.press("g");
    await expect(scene).toHaveAttribute("data-order-mode", "");

    if (kind === "LightCavalry") {
      await page.mouse.dblclick(actor.x, actor.y);
      await expect(page.locator("#selection-name")).toHaveText(
        "Light Cavalry x5",
      );
      const checkShortcuts = await monitorCommands(page);
      await expect(cell(page, 0)).toHaveAttribute("id", "patrol-units");
      await expect(cell(page, 3)).toHaveAttribute("id", "attack-move-units");
      await expect(cell(page, 5)).toHaveAttribute("id", "stance-aggressive");
      await expect(cell(page, 10)).toHaveAttribute("id", "formation-line");
      await expect(cell(page, 13)).toHaveAttribute("id", "formation-flank");
      await checkShortcuts("Light Cavalry group");
    }
  });
}

test("mixed selection uses unit commands and foreign and wildlife cards clear them", async ({
  page,
}) => {
  test.setTimeout(90_000);
  const home = [
    building(20, 1, 8190, 8187, 2),
    building(21, 1, 8186, 8186, 2, 900, true, 1),
  ];
  await inputFixture(page, "webgl2", home);
  await selectWorker(page);
  const house = screen(8191, 8188);
  await page.keyboard.down("Shift");
  await page.mouse.click(house.x, house.y);
  await page.keyboard.up("Shift");
  const card = page.locator("#selection");
  await expect(card).toHaveAttribute("data-type", "mixed");
  await expect(page.locator("#selection-name")).toHaveText(
    "2 units and buildings selected",
  );
  await expect(page.locator("#stop-units")).toBeVisible();
  await expect(page.locator("#selected-icons .unit-token")).toHaveCount(2);
  await page
    .locator('#selected-icons [data-unit-id="20"]')
    .click({ modifiers: ["Shift"] });
  await expect(card).toHaveAttribute("data-type", "unit");
  const actor = async (kind: string, id: number) => {
    const point = await page.locator("#scene").evaluate((element, id) => {
      const actors = JSON.parse(
        element.getAttribute("data-actors") ?? "[]",
      ) as { id: number; x: number; y: number }[];
      return actors.find((actor) => actor.id === id);
    }, id);
    if (!point) throw new Error(kind + " missing");
    await page.mouse.click(point.x, point.y);
    await expect(card).toHaveAttribute("data-type", kind);
    await expect(page.locator("#command-grid button")).toHaveCount(0);
  };
  await actor("animal", 7);
  await expect(page.locator("#selection-load")).toHaveText(
    "140 food remaining",
  );
  await actor("enemy", 4);
  await expect(page.locator("#selection-owner")).toHaveText("Player 2");
  await actor("enemy", 21);
  await expect(page.locator("#selection-owner")).toBeVisible();
  await expect(page.locator("#selection-owner")).toHaveText("Player 2");
  const berry = screen(8191.5, 8194.5);
  await page.mouse.click(berry.x, berry.y);
  await expect(card).toHaveAttribute("data-type", "resource");
  await expect(page.locator("#selection-name")).toHaveText("Berry bush");
  await expect(page.locator("#selection-load")).toContainText("food remaining");
  await expect(page.locator("#unit-combat")).toBeHidden();
  await expect(page.locator("#command-grid button")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(card).toHaveAttribute("data-type", "empty");
});

test("Town Center and University retain their fixed research layouts", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await inputFixture(page, "webgpu", [
    building(20, 0, 8190, 8187, 4),
    building(21, 18, 8185, 8185, 4),
  ]);
  const site = screen(8192, 8189);
  await page.mouse.click(site.x, site.y);
  await expect(page.locator("#selection-name")).toHaveText("Town Center");
  await expect(cell(page, 0)).toHaveAttribute("id", "train-villager");
  await expect(cell(page, 5)).toHaveAttribute("id", "research-loom");
  await expect(cell(page, 8)).toHaveAttribute("id", "back-to-work");
  await expect(cell(page, 9)).toHaveAttribute("id", "ungarrison");
  await expect(cell(page, 10)).toHaveAttribute("id", "research-feudal-age");
  await expect(cell(page, 14)).toHaveAttribute("id", "town-bell");

  const university = screen(8187, 8187);
  await page.mouse.click(university.x, university.y);
  await expect(page.locator("#selection-name")).toHaveText("University");
  await expect(cell(page, 0)).toHaveAttribute("id", "research-masonry");
  await expect(cell(page, 4)).toHaveAttribute("id", "research-chemistry");
  await expect(cell(page, 13)).toHaveAttribute("id", "more-commands");
  await page.keyboard.press("v");
  await expect(cell(page, 0)).toHaveAttribute("id", "research-careening");
  await expect(cell(page, 13)).toHaveAttribute("id", "previous-commands");
  await page.keyboard.press("v");
  await expect(cell(page, 0)).toHaveAttribute("id", "research-masonry");
});

test("Shift batch training keeps the Barracks grid under the pointer", async ({
  page,
}) => {
  const { commands, update } = await productionFixture(page, [
    { id: 20, kind: 6, x: 8190, y: 8187 },
  ]);
  update(playerState(0, 0, 4, 100));
  const site = screen(8191.5, 8188.5);
  await page.mouse.click(site.x, site.y);
  const train = page.getByRole("button", { name: "Train Militia" });
  await expect(train).toBeEnabled();
  const grid = page.locator("#command-grid");
  await expect(cell(page, 0)).toHaveAttribute("id", "train-villager");
  await expect(cell(page, 1)).toHaveAttribute("id", "train-spearman");
  await expect(cell(page, 14)).toHaveAttribute("id", "delete-units");
  const layout = () =>
    grid.locator("button:visible").evaluateAll((nodes) =>
      nodes.map((node) => {
        const { x, y, width, height } = node.getBoundingClientRect();
        return [node.id, x, y, width, height];
      }),
    );
  const original = await layout();
  await train.hover();
  await page.keyboard.down("Shift");
  await expect(train.locator(".train-batch")).toBeVisible();
  expect(await layout()).toEqual(original);
  await page.mouse.down();
  await page.mouse.up();
  await expect
    .poll(() => commands.filter((bytes) => bytes[0] !== 1).length)
    .toBeGreaterThan(0);
  await expect(grid.locator("#train-steward")).toHaveCount(0);
  await expect(
    page
      .locator("#production-queue")
      .getByRole("button", { name: "Cancel Militia" }),
  ).toHaveCount(5);
  expect(await layout()).toEqual(expect.arrayContaining(original));
  await page.keyboard.up("Shift");
  await expect(train.locator(".train-batch")).toBeHidden();
  expect(await layout()).toEqual(expect.arrayContaining(original));
});

test("only started foundations show progress, including the enemy's", async ({
  page,
}) => {
  const { update } = await productionFixture(page, [
    {
      id: 20,
      kind: 6,
      x: 8190,
      y: 8187,
      complete: false,
      constructionProgress: 0,
    },
    {
      id: 21,
      kind: 6,
      x: 8194,
      y: 8187,
      complete: false,
      constructionProgress: 250,
      player: 1,
    },
  ]);
  update();
  const labels = page.locator("#construction-labels progress");
  await expect(labels).toHaveCount(1);
  await expect(labels).toHaveAttribute("value", "250");
  const own = screen(8191.5, 8188.5);
  await page.mouse.click(own.x, own.y);
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-kind",
    "Barracks",
  );
  await expect(cell(page, 13)).toHaveAttribute("id", "cancel-construction");
  await expect(page.locator("#cancel-construction kbd")).toHaveText("V");
  const enemy = screen(8195.5, 8188.5);
  await page.mouse.click(enemy.x, enemy.y);
  await expect(page.locator("#selection")).toHaveAttribute(
    "data-owned",
    "false",
  );
  await expect(page.locator("#construction-progress")).toHaveAttribute(
    "value",
    "250",
  );
  await expect(page.locator("#construction-progress")).toBeVisible();
});
