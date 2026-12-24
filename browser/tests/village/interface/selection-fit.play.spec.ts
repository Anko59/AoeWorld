import { expect, type Page } from "@playwright/test";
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
        // The role orders are in the command grid (#2012), not in this panel.
        await expect(page.locator("#governor-orders")).toHaveCount(0);
        if (width === 1920)
          await page.screenshot({
            path: "../reports/e2e/governor-card.png",
          });
      }
      if (name === "Abbot with a card") {
        await expect(page.locator("#abbot-status")).toContainText(
          "Monks 10/10",
        );
        // The role orders are in the command grid (#2012), not in this panel.
        await expect(page.locator("#abbot-orders")).toHaveCount(0);
      }
      if (name === "Ranger with a card") {
        await expect(page.locator("#ranger-status")).toContainText(
          "Scouts 8/8",
        );
        // The role orders are in the command grid (#2012), not in this panel.
        await expect(page.locator("#ranger-orders")).toHaveCount(0);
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

// The bottom menu sits on the parchment (#2280): the General and Steward
// Overview tabs must not paint an opaque container over it. The Governor card
// of a full province (#2281) must fit inside the bottom panel and the viewport.
const fixture = async (page: Page) => {
  await page.addScriptTag({
    path: new URL("../fixtures/selection-states.js", import.meta.url).pathname,
  });
  await page.waitForFunction(() => "__h" in window);
};
const run = (page: Page, name: string, ...args: unknown[]) =>
  page.evaluate(
    ([f, a]) =>
      (
        window as unknown as {
          __h: Record<string, (...x: unknown[]) => Promise<void>>;
        }
      ).__h[f as string]?.(...(a as unknown[])),
    [name, args] as const,
  );

// Elements in the panel whose own background colour covers the parchment (alpha above .3).
const opaque = (page: Page, selector: string) =>
  page.evaluate((sel) => {
    const root = document.querySelector(sel);
    if (!root) return [];
    const out: string[] = [];
    for (const el of [root, ...root.querySelectorAll("*")]) {
      const cs = getComputedStyle(el);
      if (cs.display === "none" || cs.visibility === "hidden") continue;
      if (el.closest("[hidden]")) continue;
      const match = cs.backgroundColor.match(/rgba?\(([^)]+)\)/);
      if (!match) continue;
      const parts = (match[1] ?? "")
        .split(/[ ,/]+/)
        .filter(Boolean)
        .map(Number);
      const alpha = parts.length === 4 ? (parts[3] ?? 1) : 1;
      if (alpha <= 0.3 || cs.backgroundImage.includes("url(")) continue;
      const r = el.getBoundingClientRect();
      if (r.width * r.height < 600) continue;
      const id = el.id
        ? `#${el.id}`
        : el.tagName.toLowerCase() +
          (el.className ? `.${String(el.className).split(" ")[0]}` : "");
      out.push(`${id} ${cs.backgroundColor}`);
    }
    return [...new Set(out)];
  }, selector);

for (const [width, height] of [
  [1920, 1080],
  [1366, 768],
] as const) {
  test(`General and Steward overviews keep the parchment at ${width}x${height}`, async ({
    page,
  }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height });
    await nativeMenu(page);
    await fixture(page);
    const zoom = zoomFor(width);
    for (const [name, fn, args] of [
      ["General overview", "general", ["captain", 10]],
      ["Steward overview", "steward", []],
    ] as const) {
      await run(page, fn, ...args);
      const white = await opaque(page, "#selection");
      console.log(`${name} opaque: ${JSON.stringify(white)} zoom ${zoom}`);
      await page.locator("#bottom-panel").screenshot({
        path: `../reports/e2e/${fn}-overview-${width}.png`,
      });
      expect(white, `${name}: opaque containers hide the parchment`).toEqual(
        [],
      );
    }
  });

  test(`the Governor panel of a full province fits at ${width}x${height}`, async ({
    page,
  }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height });
    await nativeMenu(page);
    await fixture(page);
    await run(page, "governorProvince", 14);
    const [bottom, governor, province, viewport] = await Promise.all([
      page.locator("#bottom-panel").boundingBox(),
      page.locator("#governor-panel").boundingBox(),
      page.locator("#province-view").boundingBox(),
      page.evaluate(() => ({ w: innerWidth, h: innerHeight })),
    ]);
    if (!bottom || !governor || !province)
      throw new Error("Governor panels missing");
    await page.locator("#bottom-panel").screenshot({
      path: `../reports/e2e/governor-province-${width}.png`,
    });
    // The province seats and table sit in the bottom menu as well.
    expect(province.y + province.height).toBeLessThanOrEqual(
      bottom.y + bottom.height + 0.5,
    );
    expect(province.x + province.width).toBeLessThanOrEqual(
      bottom.x + bottom.width + 0.5,
    );
    expect(governor.x).toBeGreaterThanOrEqual(0);
    expect(governor.y).toBeGreaterThanOrEqual(0);
    expect(governor.x + governor.width).toBeLessThanOrEqual(viewport.w);
    expect(governor.y + governor.height).toBeLessThanOrEqual(viewport.h);
    expect(governor.y + governor.height).toBeLessThanOrEqual(
      bottom.y + bottom.height + 0.5,
    );
    expect(governor.y).toBeGreaterThanOrEqual(bottom.y - 0.5);
  });

  test(`a Town Center's Steward and Governor cards do not overlap at ${width}x${height}`, async ({
    page,
  }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height });
    await nativeMenu(page);
    await fixture(page);
    await run(page, "governorSteward");
    await expect(page.locator("#steward-controls")).toBeVisible();
    const [bottom, steward, governor] = await Promise.all([
      page.locator("#bottom-panel").boundingBox(),
      page.locator("#steward-controls").boundingBox(),
      page.locator("#governor-panel").boundingBox(),
    ]);
    if (!bottom || !steward || !governor) throw new Error("panels missing");
    // The Steward controls keep their own row above the Governor card.
    expect(governor.y).toBeGreaterThanOrEqual(steward.y + steward.height - 0.5);
    expect(governor.y + governor.height).toBeLessThanOrEqual(
      bottom.y + bottom.height + 0.5,
    );
  });
}

test("units lost from a selection are reported only over an empty panel", async ({
  page,
}) => {
  await nativeMenu(page);
  await page.addScriptTag({
    path: new URL("../fixtures/selection-states.js", import.meta.url).pathname,
  });
  await page.waitForFunction(() => "__h" in window);
  await page.evaluate(() =>
    (window as unknown as { __h: { unit: () => Promise<void> } }).__h.unit(),
  );
  const lost = page.locator("#fallen-record");
  await lost.evaluate((record: HTMLElement) => {
    record.textContent = "Militia lost · 4 kills · 0 razes";
    record.hidden = false;
  });
  await expect(page.locator("#selection-name")).toBeVisible();
  await expect(lost).toBeHidden();
  await page.locator("#selection").evaluate((panel: HTMLElement) => {
    panel.dataset.count = "0";
  });
  await expect(lost).toBeVisible();
  await expect(page.locator("#selection-name")).toBeHidden();
});

test("the chronicle says a province by its name, not its number", async ({
  page,
}) => {
  await nativeMenu(page);
  const said = await page.evaluate(async () => {
    const path = "/navigation/landscape/provinces/names.js";
    const names = (await import(path)) as {
      setProvinceMap: (map: unknown) => void;
      provinceWords: (
        text: string,
        tile: { x: number; y: number },
        side: number,
      ) => string;
    };
    // One labelled province, 7, fills a 2 by 2 grid over a map 20 tiles wide.
    names.setProvinceMap({
      samples: 2,
      grid: [7, 7, 7, 7],
      labels: [{ at: { x: 10, y: 10 }, name: "Ordos" }],
    });
    return [
      "A Town Center in province 7 was destroyed.",
      "A Town Center in province 9 was destroyed.",
      "Province 7 is ungoverned.",
    ].map((text) => names.provinceWords(text, { x: 12, y: 12 }, 20));
  });
  expect(said).toEqual([
    "A Town Center in Ordos was destroyed.",
    "A Town Center near Ordos was destroyed.",
    "Ordos is ungoverned.",
  ]);
});
