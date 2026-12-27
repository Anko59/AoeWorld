import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { building, inputFixture, screen, selectWorker } from "./fixture.js";

// Frozen authoritative state exercises real picking, Dock availability and
// encoded commands. Simulation tests cover the resulting load/unload and combat.
test("river Dock offers Feudal ships and hides Castle research", async ({
  page,
}) => {
  const commands = await inputFixture(
    page,
    "webgl2",
    [building(10, 9, 8188, 8190, 3)],
    false,
    0,
    undefined,
    { cargo: 0 },
  );
  const dock = screen(8189.5, 8191.5);
  await page.mouse.click(dock.x, dock.y);
  await expect(page.locator("#selection-name")).toHaveText("Dock");
  const grid = page.locator("#command-grid").locator(":scope > *");
  await expect(grid.nth(0)).toHaveAttribute("id", "train-villager");
  await expect(grid.nth(1)).toHaveAttribute("id", "train-transport-ship");
  await expect(grid.nth(3)).toHaveAttribute("id", "train-galley");
  await expect(grid.nth(10)).toHaveAttribute("id", "research-fishing-lines");
  for (const kind of [
    "galley",
    "fire-galley",
    "hulk",
    "demolition-raft",
    "transport-ship",
    "trade-cog",
  ]) {
    await expect(page.locator(`#train-${kind}`)).toBeEnabled();
  }
  await expect(page.locator("#research-war-galley")).toBeHidden();
  await page.locator("#train-galley").click();
  await expect
    .poll(() => commands.find((bytes) => bytes[0] === 5)?.slice(-2))
    .toEqual([10, 17]);
});

test("land units right-click a Transport Ship to send a bounded load order", async ({
  page,
}) => {
  const commands = await inputFixture(page, "webgl2", [], false, 0, undefined, {
    cargo: 0,
  });
  await selectWorker(page);
  const ship = screen(8193.5, 8194.5);
  await page.mouse.move(ship.x, ship.y);
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-command-cursor",
    "board",
  );
  await expect(page.locator("#transport-hint")).toHaveText(
    "Board Transport Ship",
  );
  await page.mouse.click(ship.x, ship.y, { button: "right" });
  await expect
    .poll(() => commands.find((bytes) => bytes[0] === 27)?.slice(2))
    .toEqual([1, 2, 5]);
});

test("selecting a worker after arming unload preserves its ordinary move order", async ({
  page,
}) => {
  const commands = await inputFixture(page, "webgl2", [], false, 0, undefined, {
    cargo: 2,
  });
  const ship = screen(8193.5, 8194.5);
  await page.mouse.click(ship.x, ship.y);
  await expect(page.locator("#selection-load")).toHaveText("2/20 passengers");
  await expect(page.locator(".transport-load")).toHaveText("2/20");
  await page.locator("#unload-transport").click();
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-order-mode",
    "unload",
  );
  await selectWorker(page);
  const bank = screen(8194.5, 8194.5);
  await page.mouse.click(bank.x, bank.y, { button: "right" });
  await expect
    .poll(() => commands.find((bytes) => bytes[0] === 2)?.[2])
    .toBe(2);
  expect(commands.some((bytes) => bytes[0] === 28)).toBe(false);
});

test("an empty transport can send a ferry order to a shore", async ({
  page,
}) => {
  const commands = await inputFixture(page, "webgl2", [], false, 0, undefined, {
    cargo: 0,
  });
  const ship = screen(8193.5, 8194.5);
  await page.mouse.click(ship.x, ship.y);
  await expect(page.locator("#selection-name")).toHaveText("Transport Ship");
  await page
    .getByRole("button", { name: "Ferry nearby army to a shore" })
    .click();
  const bank = screen(8194.5, 8194.5);
  await page.mouse.click(bank.x, bank.y, { button: "right" });
  await expect
    .poll(() => commands.find((bytes) => bytes[0] === 28)?.[2])
    .toBe(5);
  await expect(page.locator("#scene")).toHaveAttribute("data-order-mode", "");
});
