import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { forceCanvas, forceWebGl } from "../../rendering/backends.js";

type Actor = { kind: string; task: string };

async function actors(page: Page): Promise<Actor[]> {
  return JSON.parse(
    (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
  );
}

test("a Steward restarts a spent fishery at the Dock", async ({
  page,
  request,
}, info) => {
  test.setTimeout(150_000);
  if (info.project.name === "canvas") await forceCanvas(page);
  if (info.project.name === "firefox-webgl2") await forceWebGl(page);
  expect(
    (await request.post("/maps/reset?scenario=steward-spent-fishery")).status(),
  ).toBe(204);
  await gameAssets(page, true);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await page.evaluate(() => {
    location.hash = "x=128&y=61&zoom=0.36";
  });
  await expect(page.locator("#minimap")).toHaveAttribute(
    "data-camera-x",
    "128",
  );
  await expect
    .poll(
      async () => {
        const view = await actors(page);
        return [
          view.some((a) => a.kind === "Dock"),
          view.filter((a) => a.kind === "FishTrap").length >= 2,
          view.some((a) => a.kind === "FishingShip" && a.task === "Fishing"),
        ];
      },
      { timeout: 65_000 },
    )
    .toEqual([true, true, true]);
});
