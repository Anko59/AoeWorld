import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { skirmish } from "../skirmish.js";

// Watching the server's match by clicking, and leaving it again (#2433).
test.beforeEach(async ({ page, request }) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
});

const quit = async (page: Page) => {
  await page.getByRole("button", { name: "Menu", exact: true }).click();
  await page.getByRole("button", { name: "Quit to Main Menu" }).click();
  await expect(page.locator("#main-menu")).toBeVisible();
};

test("the main menu watches the running game", async ({ page }) => {
  await page.goto("/?skipIntro=1");
  await page.getByRole("button", { name: "Watch Game" }).click();
  await expect(page).toHaveURL(/play=1&spectate=1/);
  await expect(page.locator("#spectator")).toBeVisible();
  await expect(page.locator("#spectator tbody tr")).not.toHaveCount(0);
  await expect(page.locator("#see-everything")).toHaveAttribute(
    "aria-pressed",
    "true",
  );
});

test("the main menu offers no game that may not be watched", async ({
  page,
}) => {
  await page.route("**/spectate", (route) =>
    route.fulfill({ status: 403, body: "several people play this match" }),
  );
  await page.goto("/?skipIntro=1");
  await expect(page.locator("#main-menu")).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Watch Game" }),
  ).toBeDisabled();
});

test("a spectator who leaves does not end the match", async ({ page }) => {
  await skirmish(page, []);
  // Seen as issued: leaving loads another page, which may cut the answer off.
  const stops: string[] = [];
  page.on("request", (request) => {
    if (request.url().endsWith("/skirmish/stop")) stops.push(request.url());
  });
  // The second window of the person: it shares their token.
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  await page.goto("/?play=1&spectate=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  await quit(page);
  expect(stops).toEqual([]);
});
