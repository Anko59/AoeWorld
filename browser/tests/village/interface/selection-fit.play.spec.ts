import { expect } from "@playwright/test";
import { isolatedTest as test } from "../../../server.js";
import { nativeMenu, zoomFor } from "../fixtures/native-menu.js";

// The selection panel must never need scrolling and never hide content: every
// state that can overflow is injected into the real panel (real CSS, real
// modules, synthetic frames) and measured. Owner rule: no scrolling in the
// bottom menu, and clipping is as bad as scrolling.
const states = [
  ["5 villagers", "multi", 5, "villagers"],
  ["40 mixed units", "multi", 40],
  ["200 mixed units", "multi", 200],
  ["1000 units of 12 kinds", "multi", 1000, "many"],
  ["one unit", "unit"],
  ["General roster, 10 squads", "general", "captain", 10],
  ["General trainer sliders", "general", "trainer", 10],
  ["Steward sliders", "steward"],
  ["Town Center with a Governor card", "governor"],
  ["Abbot with a card", "abbot"],
  ["Ranger with a card", "ranger"],
  ["Castle with a Vassal and a Governor", "castleGovernor"],
  ["Town Center, queue 1, empty garrison", "tc", 1, 0],
  ["Town Center, queue 15, garrison 15", "tc", 15, 15],
  ["Town Center, queue and garrison with a Steward", "tc", 15, 15, true],
  ["Castle, queue 15, garrison 20, Vassal", "castle"],
  ["Market", "market"],
  ["foundation", "foundation"],
] as const;

type Measure = {
  scroll: string[];
  clip: string[];
  icons: { layout: string; tokens: number; minTok: number } | null;
};

for (const [width, height] of [
  [1920, 1080],
  [2560, 1440],
  [1366, 768],
  [1200, 800],
  [1201, 800],
] as const) {
  test(`the selection panel never scrolls or clips at ${width}x${height}`, async ({
    page,
  }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height });
    await nativeMenu(page);
    await page.addScriptTag({
      path: new URL("../fixtures/selection-states.js", import.meta.url)
        .pathname,
    });
    await page.waitForFunction(() => "__h" in window);
    const zoom = zoomFor(width);
    for (const [name, fn, ...args] of states) {
      await page.evaluate(
        ([f, a]) =>
          (
            window as unknown as {
              __h: Record<string, (...x: unknown[]) => Promise<void>>;
            }
          ).__h[f as string]?.(...(a as unknown[])),
        [fn, args] as const,
      );
      const m = await page.evaluate(() =>
        (
          window as unknown as { __h: { measure: () => Measure } }
        ).__h.measure(),
      );
      expect(
        m.scroll,
        `${name}: scrolls ${m.scroll.join(" | ")} ${JSON.stringify(m.icons)}`,
      ).toEqual([]);
      expect(m.clip, `${name}: clips ${m.clip.join(" | ")}`).toEqual([]);
      if (width < 1600 && fn === "castle") {
        const slider = page.getByRole("slider", { name: "Road density" });
        await slider.focus();
        await expect(page.getByRole("tooltip")).toContainText(
          "40 road tiles left",
        );
        await slider.press("Escape");
      }
      if (name === "Town Center with a Governor card") {
        await expect(page.locator("#governor-status")).toContainText(
          "Stewards 9/6",
        );
        for (const label of [
          "Set focus",
          "Found town here",
          "Train Steward here",
          "Release",
        ])
          await expect(page.getByRole("button", { name: label })).toBeVisible();
        if (width === 1920)
          await page.screenshot({
            path: "../reports/e2e/governor-card.png",
          });
      }
      if (name === "Abbot with a card") {
        await expect(page.locator("#abbot-status")).toContainText(
          "Monks 10/10",
        );
        for (const label of [
          "Attach to General",
          "Attach to town",
          "Collect relics",
          "Release",
        ])
          await expect(page.getByRole("button", { name: label })).toBeVisible();
      }
      if (name === "Ranger with a card") {
        await expect(page.locator("#ranger-status")).toContainText(
          "Scouts 8/8",
        );
        for (const label of ["Sweep here", "Watch here", "Release"])
          await expect(page.getByRole("button", { name: label })).toBeVisible();
      }
      if (name === "Castle with a Vassal and a Governor") {
        // One card at a time, at normal size; the switch flips between them.
        await expect(page.locator("#governor-panel")).toBeVisible();
        await expect(page.locator("#vassal-panel")).toBeHidden();
        await page.locator("#governor-switch").click();
        await expect(page.locator("#vassal-panel")).toBeVisible();
        await expect(page.locator("#governor-panel")).toBeHidden();
        // The choice never hides the Governor where no Vassal card competes.
        await page.evaluate(() =>
          (
            window as unknown as { __h: { governor: () => Promise<void> } }
          ).__h.governor(),
        );
        await expect(page.locator("#governor-panel")).toBeVisible();
        await page.evaluate(() =>
          (
            window as unknown as {
              __h: { castleGovernor: () => Promise<void> };
            }
          ).__h.castleGovernor(),
        );
        await page.locator("#vassal-governor-switch").click();
        await expect(page.locator("#governor-panel")).toBeVisible();
      }
      if (m.icons) {
        // Every icon stays a usable click target, even when identical units are grouped.
        expect(m.icons.minTok, `${name}: icon size`).toBeGreaterThanOrEqual(
          27 * zoom,
        );
        if (name.startsWith("200") || name.startsWith("1000"))
          expect(m.icons.layout, `${name}: grouped`).toBe("groups");
      }
      if (
        width >= 1920 &&
        (name === "5 villagers" || name.startsWith("Town Center, queue"))
      ) {
        const selector =
          name === "5 villagers"
            ? "#selected-icons .unit-token"
            : "#production-queue .unit-token";
        const tiles = await page.locator(selector).evaluateAll((nodes) =>
          nodes.map((node) => {
            const { width, height } = node.getBoundingClientRect();
            return { width, height };
          }),
        );
        expect(tiles).toHaveLength(
          name === "5 villagers" ? 5 : Number(args[0]),
        );
        for (const tile of tiles) {
          expect(tile.width).toBeGreaterThanOrEqual(40);
          expect(tile.height).toBe(tile.width);
        }
      }
      if (width >= 1920 && name === "Town Center, queue 1, empty garrison") {
        const [selection, map] = await Promise.all([
          page.locator("#selection").boundingBox(),
          page.locator("#minimap").boundingBox(),
        ]);
        if (!selection || !map) throw new Error("HUD panels missing");
        expect
          .soft(map.x - (selection.x + selection.width))
          .toBeLessThanOrEqual(8);
      }
      if (width >= 1920 && name.includes("queue")) {
        const targets = await page
          .locator("#production-queue .unit-token")
          .evaluateAll((buttons) =>
            buttons.every((button) => {
              const { x, y, width, height } = button.getBoundingClientRect();
              const hit = document.elementFromPoint(
                x + width / 2,
                y + height / 2,
              );
              return width > 0 && height > 0 && button.contains(hit);
            }),
          );
        expect
          .soft(targets, `${name}: production tiles stay clickable`)
          .toBe(true);
      }
      if (
        width >= 1920 &&
        (name === "Steward sliders" || name.endsWith("with a Steward"))
      ) {
        const [controls, selection] = await Promise.all([
          page.locator("#steward-controls").boundingBox(),
          page.locator("#selection-content").boundingBox(),
        ]);
        if (!controls || !selection) throw new Error("Steward panels missing");
        const centre = controls.x + controls.width / 2;
        expect
          .soft(
            Math.abs(centre - (selection.x + selection.width / 2)),
            `${name}: sliders are in the centre of the selection panel`,
          )
          .toBeLessThan(selection.width * 0.13);
        await expect(
          page.getByLabel("Villager cap", { exact: true }),
        ).toBeVisible();
      }
    }
  });
}
