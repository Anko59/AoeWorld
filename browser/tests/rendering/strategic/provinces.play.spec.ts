import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";

test("the province layer shows package borders and names only at far zoom", async ({
  page,
}) => {
  expect((await page.request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  // The first province request fails; the far view retries on its own.
  let provinceRequests = 0;
  await page.route(`**/maps/*/provinces`, (route) => {
    provinceRequests++;
    if (provinceRequests === 1) return route.fulfill({ status: 503 });
    return route.continue();
  });
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  const hash = process.env["AOE_E2E_LANDSCAPE_HASH"];
  if (!hash)
    throw new Error("The disposable E2E stack supplies a prepared map");
  await page.evaluate(async (hash) => {
    const response = await fetch(`/maps/${hash}`, {
      method: "POST",
      headers: {
        "x-aoeworld-controller-token":
          localStorage.getItem("aoeworld.resume-token") ?? "",
      },
    });
    if (!response.ok) throw new Error(await response.text());
  }, hash);
  await expect(page.locator("#connection")).toHaveText(/reconnect/);
  await page.getByRole("button", { name: "Menu", exact: true }).click();
  await page.getByRole("button", { name: "Reconnect to server" }).click();
  await expect(page.locator("#minimap")).toHaveAttribute("data-map-hash", hash);
  await page.evaluate(() => {
    // Fit the larger provinces' label anchors between the HUD panels.
    location.hash = "x=256&y=256&zoom=.025";
  });

  // Provinces are the far view itself: no layer button, no F7 toggle.
  await expect(page.getByRole("button", { name: /Provinces/ })).toHaveCount(0);
  const scene = page.locator("#strategic-scene");
  await expect(scene).toHaveAttribute("data-province-borders", /^[1-9]/);
  expect(provinceRequests).toBeGreaterThanOrEqual(2);
  await expect(scene).toHaveAttribute("data-province-labels", /^[1-9]/);
  expect(
    await scene.evaluate((canvas: HTMLCanvasElement) => {
      const context = canvas.getContext("2d");
      if (!context) return false;
      const pixels = context.getImageData(
        0,
        0,
        canvas.width,
        canvas.height,
      ).data;
      // The light fill of a province name must reach the visible canvas.
      for (let i = 0; i < pixels.length; i += 4) {
        if (pixels[i] === 247 && pixels[i + 1] === 223 && pixels[i + 2] === 168)
          return true;
      }
      return false;
    }),
  ).toBe(true);
  // The player's start is held without a Governor: its province is ungoverned.
  await expect(scene).toHaveAttribute("data-province-fills", /^[1-9]/);
});

test("a province is owned by your Governor, else held by most buildings", async ({
  page,
}) => {
  await page.goto("/?play=1");
  const states = await page.evaluate(async () => {
    const { holders } = await import(
      "/navigation/landscape/provinces/fills.js" as string
    );
    // Four provinces in a row of a 4x1 strip; rows of ten values per building.
    const grid = new Uint32Array(16);
    grid.set([1, 2, 3, 4]);
    const row = (x: number, mine: number) => [
      0,
      x,
      0,
      x,
      0,
      0,
      mine ? 1 : 2,
      mine,
      0,
      mine ? 1 : 2,
    ];
    const buildings = [
      ...row(0, 1), // yours with a Governor, outnumbered by a rival
      ...row(0, 0),
      ...row(0, 0),
      ...row(1, 1), // yours without a Governor
      ...row(2, 0), // a rival's
    ];
    const held = holders(buildings, grid, 4, 4, new Set([1]));
    return [1, 2, 3, 4].map((id) => held.get(id)?.state ?? "none");
  });
  expect(states).toEqual(["owned", "ungoverned", "enemy", "none"]);
});
