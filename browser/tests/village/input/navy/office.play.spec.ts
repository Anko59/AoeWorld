import { expect } from "@playwright/test";
import { test } from "../../../../server.js";
import { gameAssets } from "../../../game-assets.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("a dock fleet answers a group patrol and engages enemy sails", async ({
  page,
  request,
}, testInfo) => {
  test.setTimeout(110_000);
  await gameAssets(page);
  expect(
    (await request.post("/maps/reset?scenario=navy-offices")).status(),
  ).toBe(204);
  await page.goto("/?play=1&scenario=navy-offices#zoom=.55&renderer=webgl2");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 45_000,
  });
  const minimap = page.locator("#minimap");
  const initialX = await minimap.getAttribute("data-camera-x");
  await page
    .getByRole("button", { name: "Find next idle military unit" })
    .click();
  await expect(minimap).not.toHaveAttribute("data-camera-x", initialX ?? "");
  // The opposing squadron is fifteen tiles farther offshore. Frame both
  // fleets above the lower panel before interacting with them.
  const camera = await minimap.evaluate((map) => ({
    x: Number(map.getAttribute("data-camera-x")) + 8,
    y: Number(map.getAttribute("data-camera-y")) + 1,
  }));
  await page.evaluate(({ x, y }) => {
    location.hash = `x=${x}&y=${y}&zoom=.55&renderer=webgl2`;
  }, camera);
  await expect(minimap).toHaveAttribute("data-camera-x", String(camera.x));
  const scene = page.locator("#scene");
  await expect(scene).toHaveAttribute("data-view-painted", "true", {
    timeout: 40_000,
  });
  type Actor = {
    id: number;
    player: number;
    kind: string;
    x: number;
    y: number;
    task: string;
  };
  const actors = async (): Promise<Actor[]> =>
    JSON.parse((await scene.getAttribute("data-actors")) ?? "[]");
  const fleet = async () =>
    (await actors()).filter(
      (actor) => actor.kind === "WarGalley" && actor.player === 0,
    );
  await expect
    .poll(
      async () => {
        const ships = await fleet();
        return (
          ships.length === 2 &&
          ships.every(({ x, y }) => x > 40 && x < 640 && y > 100 && y < 360)
        );
      },
      { timeout: 20_000 },
    )
    .toBe(true);
  const [lead, wing] = await fleet();
  if (!lead || !wing) throw new Error("Both allied warships need to render");
  await page.mouse.move(
    Math.min(lead.x, wing.x) - 16,
    Math.min(lead.y, wing.y) - 16,
  );
  await page.mouse.down();
  await page.mouse.move(
    Math.max(lead.x, wing.x) + 16,
    Math.max(lead.y, wing.y) + 16,
    { steps: 8 },
  );
  await page.mouse.up();
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "2");
  await page.locator("#patrol-units").click();
  await expect(scene).toHaveAttribute("data-order-mode", "patrol");
  const enemy = (await actors()).find(
    (actor) => actor.kind === "FireGalley" && actor.player === 1,
  );
  if (!enemy) throw new Error("The opposing ships need to render");
  expect(
    await scene.evaluate(
      (canvas, { x, y }) => document.elementFromPoint(x, y) === canvas,
      enemy,
    ),
  ).toBe(true);
  await page.mouse.click(enemy.x, enemy.y, { button: "right" });
  await expect(scene).toHaveAttribute("data-order-mode", "");
  await expect
    .poll(
      async () => {
        const now = await fleet();
        return [lead, wing].every((start) => {
          const current = now.find((actor) => actor.id === start.id);
          return (
            current && Math.hypot(current.x - start.x, current.y - start.y) > 24
          );
        });
      },
      { timeout: 30_000 },
    )
    .toBe(true);
  await expect
    .poll(
      async () => (await fleet()).some((actor) => actor.task === "Attacking"),
      {
        timeout: 35_000,
      },
    )
    .toBe(true);
  const screenshot = testInfo.outputPath("fleet-patrol.png");
  await page.screenshot({ path: screenshot });
  await testInfo.attach("fleet patrol", { path: screenshot });
  await page.waitForTimeout(3000); // Keep the engagement in the recording.
});
