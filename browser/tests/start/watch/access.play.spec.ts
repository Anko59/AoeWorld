import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { ADMIN_SECRET } from "../../admin.js";
import { gameAssets } from "../../game-assets.js";

// The map without fog is for the holder of the server's secret alone.
test.beforeEach(async ({ page, request }) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
});

test("the secret is asked once, never in an address, and opens the map without fog", async ({
  page,
}) => {
  const addresses: string[] = [];
  page.on("request", (request) => addresses.push(request.url()));
  await page.goto("/?play=1&spectate=1");
  const form = page.getByRole("dialog", { name: "Admin panel" });
  await form.getByLabel("admin secret").fill("not the secret");
  await form.getByRole("button", { name: "Open" }).click();
  await expect(form.getByRole("alert")).toHaveText(/not the secret/);
  await form.getByLabel("admin secret").fill(ADMIN_SECRET);
  await form.getByRole("button", { name: "Open" }).click();
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect(page.locator("#spectator tbody tr")).not.toHaveCount(0);
  await expect(page.locator("#see-everything")).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await page.reload();
  await expect(page.locator("#spectator tbody tr")).not.toHaveCount(0);
  await expect(form).toHaveCount(0);
  expect(addresses.filter((url) => url.includes(ADMIN_SECRET))).toEqual([]);
  expect(await page.evaluate(() => document.cookie)).toBe("");
});

test("a player's menu leads to the panel and shows no map without fog", async ({
  page,
}) => {
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  await page.getByRole("button", { name: "Menu", exact: true }).click();
  await expect(
    page.locator("#game-menu").getByRole("button", { name: "Admin panel" }),
  ).toBeVisible();
  await expect(page.locator("#see-everything")).toBeHidden();
  await expect(
    page.getByRole("button", { name: "Back to my game" }),
  ).toBeHidden();
});
