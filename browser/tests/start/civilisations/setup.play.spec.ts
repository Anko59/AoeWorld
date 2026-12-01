import { expect } from "@playwright/test";
import { PNG } from "pngjs";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { completedJob, setup, skirmish } from "../skirmish.js";

test("compares the two chosen civilisations", async ({ page, request }) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  const hash = process.env["AOE_E2E_LANDSCAPE_HASH"];
  if (!hash) throw new Error("The E2E stack must supply a prepared map");
  const roster = [
    { id: 1, name: "Northlanders", emblem: "/civilisations/1/emblem" },
    { id: 2, name: "Riverfolk", emblem: "/civilisations/2/emblem" },
  ] as const;
  const pixel = new PNG({ width: 1, height: 1 });
  pixel.data.set([0, 0, 0, 255]);
  const emblem = PNG.sync.write(pixel);
  await page.route("**/civilisations/*/emblem", (route) =>
    route.fulfill({ contentType: "image/png", body: emblem }),
  );
  const rosterPath = "**/civilisations";
  await page.route(rosterPath, (route) => route.fulfill({ json: roster }));
  for (const civ of roster) {
    await page.route(`**/civilisations/${civ.id}`, (route) =>
      route.fulfill({
        json: {
          ...civ,
          description: "Team Bonus:\nFaster trade",
          tree: [
            {
              id: 4,
              name: "Field Archer",
              kind: "unit",
              available: civ.id === 1,
              age: 2,
            },
            {
              id: 7,
              name: "Navigation",
              kind: "tech",
              available: civ.id === 2,
              age: 3,
            },
          ],
        },
      }),
    );
  }
  await page.route(/\/civilisations\/match\/\d+$/, (route) =>
    route.fulfill({
      json: [
        {
          player: 0,
          civilisation: 1,
          name: roster[0].name,
          emblem: roster[0].emblem,
        },
        {
          player: 1,
          civilisation: 2,
          name: roster[1].name,
          emblem: roster[1].emblem,
        },
      ],
    }),
  );
  const server = await skirmish(page, [
    { phase: "opening_map" },
    { phase: "placing_villages" },
    { phase: "connecting_ai" },
    { phase: "ready" },
  ]);
  server.setOnPost(async (route) => {
    const headers = route.request().headers();
    const token = headers["x-aoeworld-controller-token"] ?? "";
    const activated = await page.request.post(`/maps/${hash}`, {
      headers: { "X-AoeWorld-Controller-Token": token },
    });
    expect(activated.ok()).toBeTruthy();
  });
  await completedJob(page, hash);
  await setup(page);
  await page.getByLabel("AI opponents").fill("1");
  const playerChoice = page.getByLabel("Your civilisation");
  await playerChoice.selectOption({ label: roster[0].name });
  const playerEmblem = page.locator("#start-emblem");
  await expect(playerEmblem).toHaveAttribute("src", roster[0].emblem);
  const transparent = "rgba(0, 0, 0, 0)";
  await expect(playerEmblem).not.toHaveCSS("background-color", transparent);
  await page.getByText("Opponent civilisations").click();
  const opponentChoice = page.getByLabel("AI opponent 1 civilisation");
  await expect(opponentChoice).toHaveValue("");
  await expect(opponentChoice.locator("option:checked")).toHaveText("Random");
  await opponentChoice.selectOption({ label: roster[1].name });
  await page.getByRole("button", { name: "Start Game", exact: true }).click();
  await expect
    .poll(() => server.posted)
    .toEqual([{ map_hash: hash, opponents: 1, civilisations: [1, 2] }]);
  await expect(page.locator("#start-sequence")).toBeHidden({ timeout: 60_000 });

  await page.getByRole("button", { name: "Civilisation tech tree" }).click();
  const dialog = page.getByRole("dialog", { name: "Civilisation tech tree" });
  await expect(dialog.getByText("Field Archer", { exact: true })).toBeVisible();
  await expect(dialog.getByText("Team Bonus:", { exact: false })).toBeVisible();
  const comparisonChoice = dialog.getByLabel("Compare civilisation");
  await comparisonChoice.selectOption({ label: roster[1].name });
  const comparisonEmblem = dialog.locator(".civilisation-heading img");
  await expect(comparisonEmblem).toHaveAttribute("src", roster[1].emblem);
  await expect(dialog.getByText("Navigation", { exact: true })).toBeVisible();
  await expect(dialog.getByText("Field Archer", { exact: true })).toBeHidden();
  await dialog.getByLabel("Show unavailable").check();
  const cards = dialog.getByRole("listitem");
  const archer = cards.filter({ hasText: "Field Archer" });
  await expect(archer).toContainText("Unavailable");
});
