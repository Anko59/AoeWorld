import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { stillMap } from "../../camera/still-map.js";
import { box, nativeMenu } from "../fixtures/native-menu.js";
import { fiveVillagerFixture } from "../fixtures/village.js";
import { gameAssets } from "../../game-assets.js";
import fs from "node:fs";

test("fallback minimap keeps its full map and both rows of controls in the HUD", async ({
  page,
}) => {
  await stillMap(page, "square");
  for (const width of [1280, 900]) {
    await page.setViewportSize({ width, height: 720 });
    const panel = await box(page, "#bottom-panel");
    const map = await box(page, "#minimap-map");
    const navigation = await box(page, "#map-navigation");
    expect(panel.height).toBe(208);
    expect(map.height).toBe(139);
    expect(map.y).toBeGreaterThanOrEqual(panel.y);
    expect(navigation.y).toBeGreaterThanOrEqual(map.y + map.height);
    expect(navigation.y + navigation.height).toBeLessThanOrEqual(
      panel.y + panel.height,
    );
    await expect(page.locator("#fullscreen")).toBeInViewport();
  }
});

test("HUD buttons share their frame and keep map controls outside the map", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await nativeMenu(page);
  const map = await box(page, "#minimap-map");
  for (const id of [
    "town-center",
    "recenter",
    "grid",
    "carry-indicators",
    "overview-toggle",
    "fullscreen",
    "minimap-zoom",
  ]) {
    const button = await box(page, `#${id}`);
    const centre = { x: map.x + map.width / 2, y: map.y + map.height / 2 };
    const dx = Math.max(
      button.x - centre.x,
      centre.x - button.x - button.width,
      0,
    );
    const dy = Math.max(
      button.y - centre.y,
      centre.y - button.y - button.height,
      0,
    );
    expect(dx / (map.width / 2) + dy / (map.height / 2)).toBeGreaterThanOrEqual(
      1,
    );
  }

  const zoom = page.locator("#minimap-zoom");
  const zoomBox = await box(page, "#minimap-zoom");
  await page.locator("#minimap-map").dispatchEvent("wheel", {
    deltaY: -Math.log(999.9) / 0.0015,
  });
  await expect(zoom).toHaveText("999.9×");
  expect(await box(page, "#minimap-zoom")).toEqual(zoomBox);
  await zoom.click();
  await expect(zoom).toHaveText("1×");

  const toggle = page.locator("#grid");
  const edge = () =>
    toggle.evaluate((node) => getComputedStyle(node).borderColor);
  const normal = await edge();
  await toggle.hover();
  await expect(page.getByRole("tooltip")).toHaveText("Grid (G)");
  expect(await edge()).not.toBe(normal);
  const hover = await edge();
  await page.mouse.down();
  expect(await edge()).not.toBe(hover);
  await page.mouse.up();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await page.mouse.move(640, 360);
  await expect(page.getByRole("tooltip")).toBeHidden();
  expect(await edge()).not.toBe(normal);

  const overview = page.locator("#overview-toggle");
  await overview.click();
  await expect(overview).toHaveAttribute("aria-expanded", "true");
  await page.getByRole("button", { name: "Close map overview" }).click();
  await expect(overview).toBeFocused();

  await page.locator("#menu-toggle").click();
  await expect(page.locator("#game-menu")).toBeVisible();
  for (const selector of [
    "#resume-game",
    "#pause-game",
    "#save-game",
    "#quit-game",
    "#reconnect",
  ]) {
    await expect(page.locator(selector)).toHaveCSS("border-style", "solid");
  }
  await page.keyboard.press("Tab");
  const pause = page.locator("#pause-game");
  await expect(pause).toBeFocused();
  await expect(pause).toHaveCSS("outline-width", "2px");
  await expect(page.getByRole("tooltip")).toHaveText(
    "Pause or resume the match (P)",
  );
  const options = page.getByRole("button", { name: "Settings" });
  await expect(options).toBeDisabled();
  await expect(options).toHaveCSS("cursor", "default");
  await page.keyboard.press("Escape");
  await expect(page.locator("#game-menu")).toBeHidden();
  await expect(page.locator("#menu-toggle")).toBeFocused();
});
// Slot rectangles painted in the DE panels (native crop pixels; panels render
// at half native size, scaled by min(1, viewport/1920)). Resource panel
// 1750x276: interior x30..1650 y20..92, parchment inset x1185..1265 ends the
// counter run, empty tail x1290..1630. Menu panel 756x276: interior
// x225..735 y22..98; the wooden sign x95..215 is ornament only.
const SLOTS: Record<string, [number, number]> = {
  "#counter-wood": [30, 250],
  "#counter-food": [250, 520],
  "#counter-gold": [520, 740],
  "#counter-stone": [740, 960],
  "#counter-population": [960, 1180],
  "#idle-villagers": [1290, 1460],
  "#idle-military": [1460, 1630],
};
const HOVERS: [string, RegExp][] = [
  ["#counter-wood", /Wood: [\d,]+ · \d+ villagers/],
  ["#counter-food", /Food: [\d,]+/],
  ["#counter-gold", /Gold: [\d,]+/],
  ["#counter-stone", /Stone: [\d,]+/],
  ["#counter-population", /Population: \d+\/\d+/],
  ["#idle-villagers", /Idle villagers/],
  ["#idle-military", /Idle military/],
  [".unavailable-panel", /Objectives/],
  ["#menu-toggle", /Menu/],
  ["#game-clock", /Game time:/],
  ["#age", /Age/],
];

test("top bar items sit in their painted slots and show tooltips", async ({
  page,
}) => {
  test.setTimeout(180_000);
  test.skip(
    (await gameAssets(page)) !== "local AoE II pack",
    "needs the real DE pack",
  );
  fs.mkdirSync("../.cache/topbar", { recursive: true });
  await fiveVillagerFixture(page);
  for (const [w, h] of [
    [1366, 768],
    [1920, 1080],
  ] as const) {
    const u = Math.min(1, w / 1920);
    await page.setViewportSize({ width: w, height: h });
    await page.goto("/?play=1");
    await expect(page.locator("#connection")).toHaveText("connected", {
      timeout: 30_000,
    });
    await expect(page.locator("html")).toHaveAttribute(
      "data-theme-art",
      "original",
    );
    await page.waitForTimeout(1200);
    const ids = [
      ...Object.keys(SLOTS),
      "#age",
      "#game-clock",
      ".unavailable-panel",
      "#menu-toggle",
    ];
    const boxes = await page.evaluate(
      (all: string[]) =>
        Object.fromEntries(
          all.flatMap((id) => {
            const el = document.querySelector(id);
            if (!el) return [];
            const r = el.getBoundingClientRect();
            return [
              [
                id,
                {
                  x: r.x,
                  y: r.y,
                  w: r.width,
                  h: r.height,
                  fits: el.scrollWidth <= el.clientWidth + 1,
                },
              ],
            ];
          }),
        ),
      ids,
    );
    const inside = (
      id: string,
      x0: number,
      x1: number,
      y0: number,
      y1: number,
    ) => {
      const b = boxes[id];
      if (!b) throw new Error(`${id} missing at ${w}px`);
      expect(b.x, `${id} left`).toBeGreaterThanOrEqual(x0 - 1.5);
      expect(b.x + b.w, `${id} right`).toBeLessThanOrEqual(x1 + 1.5);
      expect(b.y, `${id} top`).toBeGreaterThanOrEqual(y0 - 1.5);
      expect(b.y + b.h, `${id} bottom`).toBeLessThanOrEqual(y1 + 1.5);
      expect(b.fits, `${id} content fits slot`).toBe(true);
    };
    for (const [id, [x0, x1]] of Object.entries(SLOTS))
      inside(id, x0 * 0.5 * u, x1 * 0.5 * u, 10 * u, 46 * u);
    for (const id of [".unavailable-panel", "#menu-toggle", "#game-clock"])
      inside(id, w - 265.5 * u, w - 10.5 * u, 11 * u, 49 * u);
    const age = boxes["#age"];
    if (!age) throw new Error(`#age missing at ${w}px`);
    expect(
      Math.abs(age.x + age.w / 2 - w / 2),
      "age centred on shield",
    ).toBeLessThanOrEqual(30 * u);
    await page.screenshot({ path: `../.cache/topbar/after-${w}.png` });
    await page
      .locator("#top-bar")
      .screenshot({ path: `../.cache/topbar/after-bar-${w}.png` });
    for (const [selector, pattern] of HOVERS) {
      await page.locator(selector).hover({ force: true });
      await expect(page.locator("#button-tooltip"), selector).toBeVisible();
      await expect(page.locator("#button-tooltip"), selector).toHaveText(
        pattern,
      );
      await page.mouse.move(10, h - 10);
      await expect(page.locator("#button-tooltip")).toBeHidden();
    }
  }
});

test("age and menu hints describe available actions", async ({ page }) => {
  await stillMap(page, "square");
  const menu = page.locator("#menu-toggle");
  await expect(menu).toHaveAttribute(
    "title",
    "Menu · resume, pause, save, reconnect or quit to the main menu",
  );
  const hint = await page.evaluate(() => {
    const api = window as unknown as {
      aoeBuildings: { update: (values: Float64Array) => void };
    };
    const values = new Float64Array(1024);
    values[0] = 3;
    api.aoeBuildings.update(values);
    return document.querySelector("#age")?.getAttribute("aria-description");
  });
  expect(hint).toBe("Imperial Age reached");
});
