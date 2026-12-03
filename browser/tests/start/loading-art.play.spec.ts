import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";

test.beforeEach(async ({ page, request }) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
});

// A one-pixel JPEG stands in for the owner's local paintings (never in Git).
const pixel = Buffer.from(
  "/9j/4AAQSkZJRgABAQEASABIAAD/2wBDAP//////////////////////////////////////////////////////////////////////////////////////wgALCAABAAEBAREA/8QAFBABAAAAAAAAAAAAAAAAAAAAAP/aAAgBAQABPxA=",
  "base64",
);
const manifest = {
  version: 1,
  series: [
    {
      id: "01-kings-with-globes",
      name: "Kings with globes",
      images: ["a", "b"].map((name) => ({
        file: `01-kings-with-globes/${name}.jpg`,
        culture: name.toUpperCase(),
        width: 1,
        height: 1,
      })),
    },
    {
      id: "02-war-councils",
      name: "War councils",
      images: ["c", "d", "e"].map((name) => ({
        file: `02-war-councils/${name}.jpg`,
        culture: name.toUpperCase(),
        width: 1,
        height: 1,
      })),
    },
  ],
};

async function serveArt(page: Page, present: boolean) {
  await page.route("**/series-art/**", (route) => {
    const path = new URL(route.request().url()).pathname;
    if (!present) return route.fulfill({ status: 404, body: "missing" });
    if (path.endsWith("manifest.json"))
      return route.fulfill({ json: manifest });
    return route.fulfill({ contentType: "image/jpeg", body: pixel });
  });
}

async function openMenuWithLoadingJob(page: Page) {
  await page.route("**/maps/jobs", (route) => {
    if (route.request().method() === "GET") return route.fulfill({ json: [] });
    return route.fulfill({ json: { id: 95 } });
  });
  await page.route("**/maps/jobs/95", (route) =>
    route.fulfill({
      json: {
        id: 95,
        state: "running",
        stage: "preparing_overview",
        progress: {
          phase: "building_pyramids",
          completed: 2,
          total: 8,
          unit: "pages",
        },
      },
    }),
  );
  await page.goto("/?skipIntro=1");
}

async function startLoading(page: Page) {
  await page
    .getByRole("button", { name: "Single Player", exact: true })
    .click();
  await expect(page.locator("#connection")).toHaveText("connected");
  await page.getByRole("button", { name: "Start Game", exact: true }).click();
  await expect(page.locator("#loading-screen")).toBeVisible();
}

test("the menu and loading screen keep the bundled art when the series is absent", async ({
  page,
}) => {
  await serveArt(page, false);
  await openMenuWithLoadingJob(page);
  await expect(page.locator("#main-menu")).not.toHaveClass(/art-pending/);
  expect(
    await page
      .locator("#main-menu")
      .evaluate((node) => node.style.getPropertyValue("--menu-art")),
  ).toBe("");
  await startLoading(page);
  await expect(page.locator("#loading-art")).toBeHidden();
});
