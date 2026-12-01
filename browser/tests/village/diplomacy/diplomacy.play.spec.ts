import { expect } from "@playwright/test";
import { fallbackTest as test } from "../../rendering/backends.js";
import { gameAssets } from "../../game-assets.js";
import { centerVillage, freshHud } from "../fixtures/resources.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("shows each seat's civilisation in play", async ({ page, request }) => {
  test.setTimeout(95_000);
  await gameAssets(page, true);
  await page.route(/\/civilisations\/match\/\d+$/, (route) =>
    route.fulfill({
      json: [
        {
          player: 0,
          civilisation: 2,
          name: "Northlanders",
          emblem: "/civilisations/2/emblem",
        },
        {
          player: 1,
          civilisation: 4,
          name: "Riverfolk",
          emblem: "/civilisations/4/emblem",
        },
      ],
    }),
  );
  await page.route(/\/civilisations\/\d+\/emblem$/, (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><circle cx="6" cy="6" r="6" fill="gold"/></svg>',
    }),
  );
  expect((await request.post("/maps/reset?scenario=diplomacy")).status()).toBe(
    204,
  );
  await page.goto("/?play=1#x=115&y=104&zoom=.65");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-connected",
    "true",
  );
  await page.getByText("Scoreboard", { exact: true }).click();
  const scoreboard = page.locator("#scoreboard-players");
  for (const [name, id] of [
    ["Northlanders", 2],
    ["Riverfolk", 4],
  ] as const) {
    const row = scoreboard.getByRole("listitem").filter({ hasText: name });
    await expect(row).toBeVisible();
    await expect(row.locator("img")).toHaveAttribute(
      "src",
      `/civilisations/${id}/emblem`,
    );
    await expect(row.locator("img")).toHaveJSProperty("naturalWidth", 12);
  }
  await page.getByText("Scoreboard", { exact: true }).click();
  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  const opponent = page.locator("#diplomacy-rows").getByRole("rowheader");
  await expect(opponent).toContainText("Riverfolk");
  await expect(opponent.locator("img")).toBeVisible();
  await expect(opponent.locator("img")).toHaveAttribute(
    "src",
    "/civilisations/4/emblem",
  );
  await page.getByRole("button", { name: "Close diplomacy" }).click();

  await centerVillage(page, true);
  const owner = page.locator("#selection-owner");
  await expect(owner).toContainText("Northlanders");
  await expect(owner.locator("img")).toBeVisible();
  await expect(owner.locator("img")).toHaveAttribute(
    "src",
    "/civilisations/2/emblem",
  );
  await page.getByRole("button", { name: "Find next idle villager" }).click();
  await expect(page.locator("#selection-name")).toHaveText("Villager");
  await expect(owner).toContainText("Northlanders");
  await expect(owner.locator("img")).toBeVisible();
  await expect(owner.locator("img")).toHaveAttribute(
    "src",
    "/civilisations/2/emblem",
  );
});

test("Lyon answers through the diplomacy log and surrenders after its Town Center falls", async ({
  page,
  request,
}) => {
  test.setTimeout(95_000);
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
  await page.locator("#unpause-game").click();

  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  const stance = page.getByRole("combobox", { name: "Stance toward Lyon" });
  const log = page.getByRole("list", { name: "Message log" });
  const messageKind = page.getByRole("combobox", {
    name: "Request",
    exact: true,
  });
  await messageKind.selectOption("ally");
  await page.getByRole("button", { name: "Send request" }).click();
  await expect(log).toContainText("You → Lyon: Agree to an alliance");
  await expect(log).toContainText(
    "Lyon → You: Accepted · Agree to an alliance",
  );
  await expect(stance).toHaveValue("2");

  await messageKind.selectOption("tribute");
  await page.getByRole("button", { name: "Send request" }).click();
  await expect(log).toContainText("You → Lyon: Send 100 food");
  await expect(log).toContainText("Lyon → You: Accepted · Send 100 food");

  await stance.selectOption({ label: "Enemy" });
  await expect(stance).toHaveValue("0");
  await page.getByRole("button", { name: "Close diplomacy" }).click();
  await expect(
    page.getByRole("status").filter({ hasText: "Lyon surrendered to you." }),
  ).toBeVisible({ timeout: 30_000 });
  await page.getByRole("button", { name: "Diplomacy", exact: true }).click();
  await expect(log).toContainText("Lyon surrendered to you.");
});
