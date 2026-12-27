import { expect, type Page } from "@playwright/test";
import { fallbackTest as test } from "../../rendering/backends.js";
import { gameAssets } from "../../game-assets.js";
import { freshHud } from "../fixtures/resources.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("the scoreboard opens in far view", async ({ page, request }) => {
  await gameAssets(page, true);
  expect(
    (await request.post("/maps/reset?scenario=diplomacy-conquest")).status(),
  ).toBe(204);
  // This server plays no AI: the names of a mixed game are scripted.
  let ai = "Harvest Ledger";
  await page.route("/skirmish/players", (route) =>
    route.fulfill({
      json: Array.from({ length: 20 }, (_, at) => ({
        player: at + 1,
        ai,
      })),
    }),
  );
  await page.goto("/?play=1#x=115&y=104&zoom=.65");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  await freshHud(page);
  await page.evaluate(() => {
    location.hash = "x=115&y=104&zoom=.04";
  });
  await expect(page.locator("html")).toHaveAttribute(
    "data-lod",
    /^(markers|map)$/,
  );
  const scoreboard = page.locator("#scoreboard");
  await expect(scoreboard).toBeVisible();
  await page.getByText("Scoreboard", { exact: true }).click();
  await expect(scoreboard).toHaveJSProperty("open", true);
  await expect(
    scoreboard.getByRole("table", { name: "Player scores" }),
  ).toBeVisible();
  await expect(page.locator("#scoreboard-players")).toContainText("Lyon");
  await expect(
    scoreboard.getByRole("rowheader").filter({ hasText: "Lyon" }),
  ).toContainText("Harvest Ledger");
  // Another match may have begun meanwhile: each opening asks again.
  await page.getByText("Scoreboard", { exact: true }).click();
  await expect(scoreboard).toHaveJSProperty("open", false);
  ai = "Iron Castle Tide";
  await page.getByText("Scoreboard", { exact: true }).click();
  await expect(
    scoreboard.getByRole("rowheader").filter({ hasText: "Lyon" }),
  ).toContainText("Iron Castle Tide");
});

// The cockpit intro ("The land is yours to discover") fades over the top of the
// screen once when far view is first entered; it is not a HUD element at rest.
async function waitForCockpitIntro(page: Page) {
  await page.waitForFunction(() => {
    const intro = document.getElementById("cockpit-reveal");
    return (
      !intro ||
      intro.hidden ||
      getComputedStyle(intro).color === "rgba(0, 0, 0, 0)"
    );
  });
}

for (const [width, height] of [
  [1280, 720],
  [2560, 1440],
  [1920, 1080],
  [1366, 768],
] as const) {
  test(`the far-view scoreboard overlaps no HUD element at ${width}x${height}`, async ({
    page,
    request,
  }) => {
    test.setTimeout(95_000);
    await page.setViewportSize({ width, height });
    await gameAssets(page, true);
    expect(
      (await request.post("/maps/reset?scenario=diplomacy-conquest")).status(),
    ).toBe(204);
    await page.goto("/?play=1#x=115&y=104&zoom=.65");
    await expect(page.locator("#scene")).toHaveAttribute(
      "data-connected",
      "true",
    );
    await freshHud(page);
    await page.evaluate(() => {
      location.hash = "x=115&y=104&zoom=.04";
    });
    await expect(page.locator("html")).toHaveAttribute(
      "data-lod",
      /^(markers|map)$/,
    );
    await waitForCockpitIntro(page);
    const scoreboard = page.locator("#scoreboard");
    await page.evaluate(() => {
      document.documentElement.dataset.themeArt = "original";
      document.documentElement.dataset.farArt = "original";
      // Keep a production button active across the paused fixture's HUD refreshes.
      const activity = Reflect.get(window, "aoeActivity");
      const update = activity.update;
      activity.update = () => update([0, 0, 19, 500, 40]);
      activity.update();
    });
    await expect(
      page.locator("#kingdom-activity button").first(),
    ).toBeVisible();
    const legend = await page.locator("#strategic-map-key").boundingBox();
    const minimap = await page.locator("#minimap").boundingBox();
    if (!legend || !minimap) throw Error("Missing legend or minimap");
    expect(legend.x + legend.width).toBeLessThanOrEqual(minimap.x);
    // The scale line keeps to its own row, below the words of the legend.
    const row = async (part: string) =>
      page.locator(`#strategic-map-key ${part}`).boundingBox();
    const words = await row("> div:first-child");
    const line = await row(".map-scale i");
    if (!words || !line) throw Error("Missing legend rows");
    expect(line.y).toBeGreaterThanOrEqual(words.y + words.height);
    // The zoom label stays clear of the age's name.
    const age = await page.locator("#age-name").boundingBox();
    const zoom = await page.locator("#strategic-label").boundingBox();
    if (!age || !zoom) throw Error("Missing age or zoom label");
    expect(zoom.y).toBeGreaterThanOrEqual(age.y + age.height);
    for (const open of [false, true]) {
      if (
        (await scoreboard.evaluate((el) => (el as HTMLDetailsElement).open)) !==
        open
      )
        await scoreboard.locator("summary").click();
      await expect(scoreboard).toHaveJSProperty("open", open);
      await page.screenshot({
        path: `../reports/e2e/2320-after-${width}-${open ? "open" : "closed"}.png`,
      });
      const collisions = await scoreboard.evaluate((panel) => {
        const box = panel.getBoundingClientRect();
        return Array.from(
          document.querySelectorAll("button, [role=button], summary"),
        )
          .filter((button) => {
            if (
              panel.contains(button) ||
              !button.checkVisibility({
                checkVisibilityCSS: true,
                checkOpacity: true,
              })
            )
              return false;
            const r = button.getBoundingClientRect();
            return (
              r.width &&
              r.height &&
              r.right > box.left &&
              r.left < box.right &&
              r.bottom > box.top &&
              r.top < box.bottom
            );
          })
          .map(
            (button) =>
              button.id ||
              button.getAttribute("aria-label") ||
              button.textContent,
          );
      });
      expect.soft(collisions).toEqual([]);
    }
    await expect(page.locator("#scoreboard-players")).toContainText("Lyon");
    const overlaps = await page.evaluate(() => {
      const panel = document.getElementById("scoreboard");
      if (!panel) throw new Error("The scoreboard is missing");
      const box = panel.getBoundingClientRect();
      const hits: string[] = [];
      for (const el of Array.from(document.querySelectorAll("body *"))) {
        if (panel.contains(el) || el.contains(panel)) continue;
        if (el.closest("#scene, [hidden], [inert]")) continue;
        const style = getComputedStyle(el);
        if (
          style.display === "none" ||
          style.visibility === "hidden" ||
          Number(style.opacity) === 0
        )
          continue;
        const rect = el.getBoundingClientRect();
        if (rect.width === 0 || rect.height === 0) continue;
        // Full-screen layers (the scene, the far footprint) are not HUD elements.
        if (rect.width * rect.height > 0.5 * innerWidth * innerHeight) continue;
        const overlaps =
          rect.right > box.left &&
          rect.left < box.right &&
          rect.bottom > box.top &&
          rect.top < box.bottom;
        if (overlaps) {
          const id = el.id ? `#${el.id}` : "";
          const cls =
            typeof el.className === "string" ? el.className.trim() : "";
          hits.push(
            `${el.tagName.toLowerCase()}${id}${cls ? `.${cls.split(/\s+/).join(".")}` : ""}`,
          );
        }
      }
      return hits;
    });
    expect(overlaps).toEqual([]);
  });
}
