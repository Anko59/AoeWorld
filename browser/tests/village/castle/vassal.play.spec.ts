import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { actors, select } from "../fixtures/actors.js";
import { menuFrames } from "../fixtures/menu-frames.js";
import { readable } from "../fixtures/text-boxes.js";

test("Castle Overview shows Vassal orders and jumps to a work site", async ({
  page,
  request,
}) => {
  await gameAssets(page, true);
  await menuFrames(page, "definitive");
  const reset = await request.post("/maps/reset?scenario=vassal-defense");
  expect(reset.status()).toBe(204);
  await page.goto("/?play=1&skipIntro=1#x=92&y=92&zoom=.8");
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect
    .poll(async () => (await actors(page)).map((actor) => actor.kind))
    .toContain("Castle");
  await select(page, "Castle");
  const panel = page.locator("#vassal-panel");
  await expect(panel).toBeVisible();
  for (const width of [1920, 1280]) {
    await page.setViewportSize({ width, height: (width * 9) / 16 });
    await expect(page.locator("#building-panel")).toBeHidden();
    await expect(panel.getByRole("slider")).toHaveCount(3);
    await expect(panel.locator(".vassal-effect").first()).toBeVisible();
    await expect
      .poll(() =>
        panel.evaluate(
          (node) => node.clientWidth === node.parentElement?.clientWidth,
        ),
      )
      .toBe(true);
  }
  await readable(page);
  const job = panel.locator("button.vassal-job").first();
  await expect(job).toBeVisible();
  await page.keyboard.press("p");
  await expect(page.locator("#game-paused")).toBeVisible();
  const site = await job.getAttribute("data-job");
  const coordinates = site?.match(/ at (\d+), (\d+)$/);
  if (!coordinates) throw new Error("Missing work site");
  await panel.getByRole("button", { name: `Show ${site} on the map` }).click();
  const x = Number(coordinates[1]) + 0.5;
  const y = Number(coordinates[2]) + 0.5;
  expect(new URL(page.url()).hash).toContain(`#x=${x}&y=${y}&`);
  await page.locator("#tab-details").click();
  await expect(page.locator("#garrison-panel")).toBeVisible();
});

test("the manager reserve follows the realm across menus", async ({
  page,
  request,
}) => {
  await gameAssets(page, true);
  const reset = await request.post("/maps/reset?scenario=vassal-defense");
  expect(reset.status()).toBe(204);
  await page.goto("/?play=1&skipIntro=1#x=92&y=92&zoom=.8");
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect
    .poll(async () => (await actors(page)).map((actor) => actor.kind))
    .toContain("Castle");
  await select(page, "Castle");
  const button = page.locator("#vassal-panel [data-open-reserve]");
  await button.click();
  const panel = page.getByRole("dialog", { name: "Manager reserve" });
  await expect(panel.locator("output")).toHaveText("10%");
  await expect(panel.locator("tbody tr")).toHaveCount(4);
  await panel.getByRole("button", { name: "Keep today's stock" }).click();
  await expect(panel.locator("output")).toHaveText("Fixed");
  await panel.getByRole("button", { name: "Close reserve" }).click();
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.locator("#counter-wood").click();
  await expect(panel.locator("output")).toHaveText("Fixed");
  await panel.getByRole("slider").press("End");
  await expect(panel.locator("output")).toHaveText("100%");
  for (const cell of await panel.locator("tbody td:last-child").all()) {
    await expect(cell).toHaveText("0");
  }
  await panel.getByRole("slider").press("Home");
  await expect(panel.locator("output")).toHaveText("0%");
  await expect(panel.locator("tbody td:nth-child(4)").first()).toHaveText("0");
});
