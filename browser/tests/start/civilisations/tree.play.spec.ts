import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { setup, skirmish } from "../skirmish.js";

const barracks = {
  id: 12,
  name: "Barracks",
  kind: "building",
  age: 1,
  node_type: "BuildingTech",
};
const range = {
  id: 87,
  name: "Archery Range",
  kind: "building",
  age: 2,
  node_type: "BuildingTech",
  link: 12,
  link_kind: "BuildingTech",
};
const spear = {
  id: 93,
  name: "Spearman",
  kind: "unit",
  building: 12,
  age: 2,
  node_type: "Unit",
};
const pike = {
  id: 358,
  name: "Pikeman",
  kind: "unit",
  building: 12,
  age: 3,
  node_type: "UnitUpgrade",
  link: 93,
  link_kind: "Unit",
};
const unrelated = {
  id: 19,
  name: "Independent research",
  kind: "tech",
  building: 12,
  age: 4,
  node_type: "Research",
  link: 93,
  link_kind: "BuildingTech",
};
const dock = { ...barracks, id: 45, name: "Dock" };
const blacksmith = { ...range, id: 103, name: "Blacksmith", link: null };
const fishTrap = {
  ...dock,
  id: 199,
  name: "Fish Trap",
  building: dock.id,
  age: 2,
  node_type: "BuildingNonTech",
};
const fletching = {
  ...unrelated,
  id: 199,
  name: "Fletching",
  building: blacksmith.id,
  age: 2,
  link: null,
};
const fishingLines = {
  ...fletching,
  id: 906,
  name: "Fishing Lines",
  building: dock.id,
  link: fishTrap.id,
  link_kind: "Research",
};

test("maps DE icons and typed upgrade lines to building rows and age columns", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await gameAssets(page);
  await skirmish(page, []);
  const roster = [
    { id: 1, name: "Northlanders" },
    { id: 2, name: "Riverfolk" },
  ];
  const nodes = [
    barracks,
    range,
    spear,
    pike,
    unrelated,
    { ...spear, building: 87, name: "Guard Spearman" },
    dock,
    blacksmith,
    fishTrap,
    fletching,
    fishingLines,
  ];
  await page.route("**/civilisations", (route) =>
    route.fulfill({ json: roster }),
  );
  for (const civ of roster) {
    await page.route(`**/civilisations/${civ.id}`, (route) =>
      route.fulfill({
        json: {
          ...civ,
          tree: nodes.map((node) => ({
            ...node,
            available: node !== pike || civ.id === 1,
          })),
        },
      }),
    );
  }
  await setup(page);
  await page.getByRole("button", { name: "View tech tree" }).click();
  const dialog = page.getByRole("dialog", { name: "Civilisation tech tree" });
  const tree = dialog.getByRole("table");
  await expect(tree.getByRole("columnheader")).toHaveText([
    "Building",
    "Dark Age",
    "Feudal Age",
    "Castle Age",
    "Imperial Age",
  ]);
  const barracksRow = tree
    .getByRole("row")
    .filter({ has: page.getByRole("rowheader", { name: "Barracks" }) });
  const columns = barracksRow.getByRole("cell");
  await expect(
    columns.nth(1).getByText("Spearman", { exact: true }),
  ).toBeVisible();
  const target = columns
    .nth(2)
    .locator(".technology-tile")
    .filter({ hasText: "Pikeman" });
  await expect(target.locator("[data-ui-group=units]")).toHaveAttribute(
    "data-ui-id",
    "358",
  );
  await expect(
    columns.nth(3).locator("[data-ui-group=technologies]"),
  ).toHaveAttribute("data-ui-id", "19");

  const slot = target.locator(".technology-icon");
  const fallback = slot.locator(".fallback-icon use");
  await expect(fallback).toBeVisible();
  await expect(slot.locator(".fallback-icon")).toHaveAttribute(
    "viewBox",
    "0 0 48 48",
  );
  const insets = await slot.evaluate((element) => {
    // Measure rendered SVG and HTML in the same viewport coordinate space.
    const tile = element.getBoundingClientRect();
    const mark = element.querySelector(".fallback-icon use");
    if (!mark) throw new Error("Missing fallback glyph");
    const ink = mark.getBoundingClientRect();
    return [
      ink.left - tile.left,
      ink.top - tile.top,
      tile.right - ink.right,
      tile.bottom - ink.bottom,
    ];
  });
  expect(Math.min(...insets)).toBeGreaterThanOrEqual(0);

  const from = await columns
    .nth(1)
    .locator(".technology-tile")
    .getAttribute("data-node");
  const to = await target.getAttribute("data-node");
  const links = tree.locator(".technology-links > path");
  const curve = tree.locator(`path[data-from="${from}"][data-to="${to}"]`);
  const tile = (name: string) =>
    tree
      .locator(".technology-tile")
      .filter({ has: page.getByText(name, { exact: true }) });
  await expect(tile("Fishing Lines")).toHaveAttribute(
    "title",
    /Linked from Fish Trap/,
  );
  const fishTrapKey = await tile("Fish Trap").getAttribute("data-node");
  const fishingLinesKey = await tile("Fishing Lines").getAttribute("data-node");
  const dockCurve = tree.locator(
    `path[data-from="${fishTrapKey}"][data-to="${fishingLinesKey}"]`,
  );
  await expect(dockCurve).toHaveCount(1);
  await expect(tile("Archery Range")).toHaveAttribute(
    "title",
    /Linked from Barracks/,
  );
  await expect(links).toHaveCount(3);
  await expect(curve).toHaveAttribute("d", /^M.+H.+V.+H/);
  const before = await curve.getAttribute("d");
  expect(before).toBeTruthy();
  await page.setViewportSize({ width: 2560, height: 1440 });
  await expect(curve).not.toHaveAttribute("d", before ?? "");

  await dialog.getByLabel("Compare civilisation").selectOption("2");
  await expect(target.getByText("Unavailable", { exact: true })).toBeVisible();
  await expect(target.locator(".technology-icon")).toHaveCSS(
    "filter",
    "grayscale(1) brightness(0.66)",
  );
  await expect(curve).toHaveAttribute("data-unavailable", "");
  await dialog.getByLabel("Show unavailable").uncheck();
  await expect(target).toHaveCount(0);
  await expect(links).toHaveCount(2);
  await dialog.getByLabel("Show unavailable").check();
  await dialog.getByLabel("Search tree").fill("Pikeman");
  await expect(target).toBeVisible();
  await expect(target).toHaveAttribute("title", /Linked from Spearman/);
  await expect(links).toHaveCount(0);
});
