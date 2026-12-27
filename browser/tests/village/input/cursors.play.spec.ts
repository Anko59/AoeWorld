import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { dropOffSelectionOrder } from "../../wire/handshake.js";
import { building, inputFixture, screen, selectWorker } from "./fixture.js";

test.use({ video: "on" });

test("an enemy inside a friendly shelter keeps the attack cursor and order", async ({
  page,
}, info) => {
  test.setTimeout(90_000);
  const commands = await inputFixture(
    page,
    info.project.name === "webgpu" ? "webgpu" : "webgl2",
    [building(20, 0, 8188, 8191, 4)],
    true,
  );
  await selectWorker(page);
  const enemy = screen(8189.5, 8192.5);
  await page.mouse.move(enemy.x, enemy.y);
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-command-cursor",
    "attack",
  );
  // The pack's art replaces the plain crosshair, which stays behind it.
  await expect
    .poll(() =>
      page.locator("#scene").evaluate((c) => getComputedStyle(c).cursor),
    )
    .toMatch(/^url\(.+crosshair$/);
  await page.mouse.click(enemy.x, enemy.y, { button: "right" });
  await expect.poll(() => commands.at(-1)?.[0]).toBe(7);
  expect(commands.at(-1)?.at(-1)).toBe(4);
});

test("a completed farm offers work feedback and receives a farm order", async ({
  page,
}, info) => {
  test.setTimeout(90_000);
  const commands = await inputFixture(
    page,
    info.project.name === "webgpu" ? "webgpu" : "webgl2",
    [building(30, 5, 8197, 8188, 5, 900, true, 0, 175)],
  );
  await selectWorker(page);
  const farm = screen(8199, 8190);
  await page.mouse.move(farm.x, farm.y);
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-command-cursor",
    "gather",
  );
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-gather-kind",
    "forage",
  );
  await page.screenshot({
    path: `../.cache/showcase/farm-cursor-${info.project.name}.png`,
  });
  await page.mouse.click(farm.x, farm.y, { button: "right" });
  await expect.poll(() => commands.at(-1)?.[0]).toBe(11);
  expect(commands.at(-1)?.at(-1)).toBe(30);
});

test("Garrison mode names a friendly shelter and rejects open ground", async ({
  page,
}) => {
  const commands = await inputFixture(
    page,
    "webgl2",
    [building(20, 0, 8188, 8191, 4, 800)],
    true,
  );
  await selectWorker(page);
  await page.locator("#garrison").click();
  const scene = page.locator("#scene");
  await expect(scene).toHaveAttribute("data-order-mode", "garrison");
  const elsewhere = screen(8197.5, 8195.5);
  await page.mouse.move(elsewhere.x, elsewhere.y);
  await expect(scene).toHaveAttribute("data-command-cursor", "forbidden");
  const shelter = screen(8190, 8193);
  await page.mouse.move(shelter.x, shelter.y);
  await expect(scene).toHaveAttribute("data-command-cursor", "garrison");
  await page.mouse.click(shelter.x, shelter.y);
  await expect.poll(() => commands.at(-1)?.at(-1)).toBe(20);
});

test("a right click on the Town Center unloads and never garrisons", async ({
  page,
}) => {
  const commands = await inputFixture(
    page,
    "webgl2",
    [building(20, 0, 8188, 8191, 4)],
    true,
    0,
    undefined,
    { carried: true },
  );
  await selectWorker(page);
  const scene = page.locator("#scene");
  const center = screen(8190, 8193);
  await page.mouse.move(center.x, center.y);
  await expect(scene).toHaveAttribute("data-command-cursor", "drop-off");
  await expect(scene).toHaveAttribute("data-unload-kind", "wood");
  await page.mouse.click(center.x, center.y, { button: "right" });
  await expect.poll(() => commands.at(-1)?.[0]).toBe(dropOffSelectionOrder);
  // One villager, number 2, to building 20.
  expect(commands.at(-1)?.slice(-3)).toEqual([1, 2, 20]);
});
