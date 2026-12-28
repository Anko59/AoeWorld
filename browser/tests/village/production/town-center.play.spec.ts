import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { selectWorker } from "../input/fixture.js";
import { playerState, productionFixture } from "./fixture.js";

test.setTimeout(90_000);

test("villagers see additional Town Centers from Castle Age", async ({
  page,
}) => {
  const { update } = await productionFixture(page, []);
  await selectWorker(page);
  await page.locator("#build-menu").click();
  const build = page.locator("#build-town-center");
  await expect(build).toBeVisible();
  await expect(build).toBeDisabled();
  update(playerState(1, 2 ** 2));
  await expect(build).toBeDisabled();
  update(playerState(2, 2 ** 2 + 2 ** 14));
  await expect(build).toBeEnabled();
  await build.click();
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-order-mode",
    "build",
  );
});

// Building kind 24 is the Wonder, shown as the Palace (#1973). Castle Age is
// age 2 with Feudal and Castle researched (techs 2 and 14).
const palaceSeats = [
  ["chancellor", "Chancellor"],
  ["marshal", "Marshal"],
  ["admiral", "Admiral"],
  ["spymaster", "Spymaster"],
  ["high-chaplain", "High Chaplain"],
  ["master-of-coin", "Master of Coin"],
];

test("a Castle Age village with a Palace shows the six council seats at 1000 gold each", async ({
  page,
}) => {
  const { update } = await productionFixture(
    page,
    [{ id: 40, kind: 24, x: 8185, y: 8190 }],
    2,
    2 ** 2 + 2 ** 14,
  );
  const actor = await page.locator("#scene").evaluate((canvas) =>
    (
      JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
        id: number;
        x: number;
        y: number;
      }[]
    ).find((actor) => actor.id === 40),
  );
  if (!actor) throw new Error("Palace missing");
  await page.mouse.click(actor.x, actor.y);
  await expect(page.locator("#selection-name")).toHaveText("Palace");
  for (const [slug, name] of palaceSeats) {
    const train = page.locator(`#train-${slug}`);
    await expect(train, name).toBeVisible();
    await expect(train, name).toBeEnabled();
    await expect(train, name).toHaveAttribute("title", /1000 gold/);
    await expect(train, name).not.toHaveAttribute("title", /food|wood|stone/);
  }
  // The council board shows every seat, all vacant until one is trained (#2021).
  const tiles = page.locator("#council-seats .seat-tile");
  await expect(tiles).toHaveCount(6);
  const rule = page.locator("#council-seats .seat-rule");
  await expect(rule).toContainText("0 of 6 seats filled");
  await expect(rule).toContainText("open the Palace for reports");
  await expect(
    page.locator('#council-seats .seat-tile[data-state="vacant"]'),
  ).toHaveCount(6);
  // The Palace screen (#2027) shows each seat, the truth about it and where to fill it.
  await page.route("**/game/council", (route) =>
    route.fulfill({ json: { available: false, seats: {} } }),
  );
  await page.getByRole("button", { name: "Open the Palace" }).click();
  const screen = page.locator("#palace-screen");
  await expect(screen).toBeVisible();
  await expect(screen).toContainText("No adviser");
  await expect(screen.locator(".palace-seat")).toHaveCount(6);
  // Nothing is sold while a seat does nothing.
  await expect(screen.getByRole("button", { name: /Appoint/ })).toHaveCount(0);
  await expect(screen.getByText("Train from the Palace panel")).toHaveCount(6);
  await expect(screen.locator('[data-seat="Marshal"]')).toContainText(
    "(Castle)",
  );
  await expect(screen.locator('[data-seat="Admiral"]')).toContainText(
    "cannot be trained yet",
  );
  await screen.getByRole("button", { name: "Close" }).click();
  await expect(screen).toBeHidden();
  // Dark Age cannot train them.
  update(playerState(0));
  await expect(page.locator("#train-chancellor")).toBeDisabled();
});
