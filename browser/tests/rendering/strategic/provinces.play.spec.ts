import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";

test("the province layer shows package borders and names only at far zoom", async ({
  page,
}) => {
  expect((await page.request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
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

  const layer = page.getByRole("button", { name: /Provinces F7/ });
  await expect(layer).toHaveAttribute("aria-pressed", "false");
  let provinceRequests = 0;
  await page.route(`**/maps/${hash}/provinces`, (route) => {
    provinceRequests++;
    if (provinceRequests === 1) return route.fulfill({ status: 503 });
    return route.continue();
  });
  await layer.click();
  const scene = page.locator("#strategic-scene");
  await expect(scene).toHaveAttribute("data-province-borders", /^[1-9]/);
  expect(provinceRequests).toBe(2);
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
  await page.keyboard.press("F7");
  await expect(layer).toHaveAttribute("aria-pressed", "false");
  await expect(scene).toHaveAttribute("data-province-borders", "0");
  await expect(scene).toHaveAttribute("data-province-labels", "0");
  await page.evaluate(() => {
    location.hash = "x=256&y=256&zoom=.5";
  });
  await expect(layer).toBeHidden();
});
