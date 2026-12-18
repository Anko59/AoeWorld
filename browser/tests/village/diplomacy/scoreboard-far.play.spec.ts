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
    if (!(await scoreboard.evaluate((el) => (el as HTMLDetailsElement).open))) {
      await page.getByText("Scoreboard", { exact: true }).click();
    }
    await expect(scoreboard).toHaveJSProperty("open", true);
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
