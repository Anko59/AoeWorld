import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { ownersFixture } from "../rendering/fixtures/owners.js";
import { fiveVillagerFixture } from "../village/fixtures/village.js";
import { stillMap, type Still } from "./still-map.js";

/**
 * The actors of the live client's minimap, once it knows a building. It asks
 * for single buildings only where it draws them: zoomed in from 4x.
 */
async function liveActors(page: Page) {
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  await page.locator("#minimap-map").hover();
  await page.mouse.wheel(0, -1_800);
  await expect
    .poll(async () =>
      Number(await page.locator("#minimap").getAttribute("data-minimap-zoom")),
    )
    .toBeGreaterThan(4);
  const records = await page.evaluate(
    () =>
      new Promise<number[]>((resolve) => {
        const navigation = Reflect.get(window, "aoeNavigation") as {
          actors(records: Float64Array): void;
        };
        const original = navigation.actors;
        navigation.actors = (records) => {
          original(records);
          const kinds = records.filter((_, index) => index % 5 === 0);
          const building = kinds.some((kind) => (kind & 1) === 1);
          const own = kinds.some((kind) => (kind & 8) === 8);
          if (!building || !own) return;
          navigation.actors = original;
          resolve(Array.from(records));
        };
      }),
  );
  const actors = Array.from({ length: records.length / 5 }, (_, index) => ({
    building: !!((records[index * 5] ?? 0) & 1),
    own: !!((records[index * 5] ?? 0) & 8),
    owner: records[index * 5 + 3],
  }));
  const local = actors.find(({ building, own }) => own && !building)?.owner;
  return actors
    .filter(({ building }) => building)
    .map(({ own, owner }) => ({ own, local: owner === local }));
}

test("the client marks its own buildings as its own, like its units", async ({
  page,
}) => {
  await gameAssets(page, true);
  await fiveVillagerFixture(page);
  expect(await liveActors(page)).toEqual([{ own: true, local: true }]);
});

test("the client leaves a rival's building without the mark of its own", async ({
  page,
}) => {
  await gameAssets(page, true);
  // Its town centre belongs to player 3, its scout to the local player 0.
  await ownersFixture(page);
  expect(await liveActors(page)).toEqual([{ own: false, local: false }]);
});

test("the marker is above the map and below the buttons over it", async ({
  page,
}) => {
  await stillMap(page, "native");
  const buttons = ["carry-indicators", "fullscreen", "minimap-zoom"];
  const stacks = await page.evaluate(async (buttons) => {
    const still = Reflect.get(window, "still") as Still;
    // The order of hits is the order of painting, once the marker takes them.
    const style = document.createElement("style");
    style.textContent =
      "#minimap-marker, #minimap-marker * { pointer-events: all !important; }";
    document.head.append(style);
    const stacks = [];
    for (const id of buttons) {
      const button = document.getElementById(id);
      if (!button) throw new Error(`#${id} is missing`);
      const box = button.getBoundingClientRect();
      const { left, top, width, height } = still.map;
      const x = left + width / 2;
      const y = top + height / 2;
      // The controls live outside the diamond. Introduce an overlap to test
      // the paint order independently of their production positions.
      // The round socket clips its buttons, so the whole group travels.
      const group = button.parentElement;
      if (!group) throw new Error(`#${id} has no group`);
      group.style.translate = `${x - box.left - box.width / 2}px ${y - box.top - box.height / 2}px`;
      still.present(...still.at(0, 0));
      await still.frames(2);
      const hits = document
        .elementsFromPoint(x, y)
        .map(
          (node) =>
            node.closest("#minimap-marker,#minimap-map,button")?.id ?? "",
        );
      stacks.push([...new Set(hits)].filter((hit) => hit !== ""));
      group.style.removeProperty("translate");
    }
    return stacks;
  }, buttons);
  expect(stacks.map((stack) => stack.slice(0, 3))).toEqual(
    buttons.map((id) => [id, "minimap-marker", "minimap-map"]),
  );
});
