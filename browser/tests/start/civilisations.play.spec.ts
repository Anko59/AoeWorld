import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { completedJob, setup, skirmish } from "./skirmish.js";

test("selects a civilisation for each seat and compares their trees in game", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  const hash = process.env["AOE_E2E_LANDSCAPE_HASH"];
  if (!hash) throw new Error("The E2E stack must supply a prepared map");
  const roster = [
    { id: 1, name: "Northlanders" },
    { id: 2, name: "Riverfolk" },
  ];
  await page.route("**/civilisations", (route) => route.fulfill({ json: roster }));
  for (const civ of roster) {
    await page.route(`**/civilisations/${civ.id}`, (route) =>
      route.fulfill({
        json: {
          ...civ,
          description: "Team Bonus:\nFaster trade",
          tree: [
            { id: 4, name: "Field Archer", kind: "unit", available: civ.id === 1, age: 2 },
            { id: 7, name: "Navigation", kind: "tech", available: civ.id === 2, age: 3 },
          ],
        },
      }),
    );
  }
  await page.route("**/civilisations/match", (route) => route.fulfill({
    json: [{ player: 0, civilisation: 1 }, { player: 1, civilisation: 2 }],
  }));
  const server = await skirmish(page, [
    { phase: "opening_map" },
    { phase: "placing_villages" },
    { phase: "connecting_ai" },
    { phase: "ready" },
  ]);
  server.setOnPost(async (route) => {
    const token = route.request().headers()["x-aoeworld-controller-token"] ?? "";
    const activated = await page.request.post(`/maps/${hash}`, {
      headers: { "X-AoeWorld-Controller-Token": token },
    });
    expect(activated.ok()).toBeTruthy();
  });
  await completedJob(page, hash);
  await setup(page);
  await page.getByLabel("AI opponents").fill("1");
  await page.getByLabel("Your civilisation").selectOption({ label: "Northlanders" });
  await page.getByText("Opponent civilisations").click();
  await page.getByLabel("AI opponent 1 civilisation").selectOption({ label: "Riverfolk" });
  await page.getByRole("button", { name: "Start Game", exact: true }).click();
  await expect.poll(() => server.posted).toEqual([
    { map_hash: hash, opponents: 1, civilisations: [1, 2] },
  ]);
  await expect(page.locator("#start-sequence")).toBeHidden({ timeout: 60_000 });

  await page.getByRole("button", { name: "Civilisation tech tree" }).click();
  const dialog = page.getByRole("dialog", { name: "Civilisation tech tree" });
  await expect(dialog.getByText("Field Archer", { exact: true })).toBeVisible();
  await expect(dialog.getByText("Team Bonus:", { exact: false })).toBeVisible();
  await dialog.getByLabel("Compare civilisation").selectOption({ label: "Riverfolk" });
  await expect(dialog.getByText("Navigation", { exact: true })).toBeVisible();
  await expect(dialog.getByText("Field Archer", { exact: true })).toBeHidden();
  await dialog.getByLabel("Show unavailable").check();
  await expect(dialog.getByRole("listitem").filter({ hasText: "Field Archer" })).toContainText(
    "Unavailable",
  );
});
