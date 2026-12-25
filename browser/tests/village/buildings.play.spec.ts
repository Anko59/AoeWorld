import { expect } from "@playwright/test";
import { mkdir, writeFile } from "node:fs/promises";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { centerVillage } from "./fixtures/resources.js";

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

test("villager build menu places a House and watches authoritative completion", async ({
  page,
  request,
}) => {
  test.setTimeout(210_000);
  expect((await request.post("/maps/reset")).status()).toBe(204);
  const assets = await gameAssets(page);
  // A supported trial pack must exercise the full flow even without DE art.
  await page.route("**/asset-pack/buildings/**", (route) =>
    route.fulfill({
      status: 404,
      body: "Trial pack without optional DE overlay",
    }),
  );
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await centerVillage(page);
  const actors = async () =>
    JSON.parse(
      (await page.locator("#scene").getAttribute("data-actors")) ?? "[]",
    ) as {
      id: number;
      kind: string;
      x: number;
      y: number;
      hp: number;
      maxHp: number;
      selected?: boolean;
    }[];
  await mkdir("../.cache/client-shots", { recursive: true });
  await writeFile(
    "../.cache/client-shots/start-actors.json",
    JSON.stringify(await actors()),
  );
  expect(
    await page.evaluate(async () => {
      const game = await import(
        new URL("/pkg/aoe_client.js", location.href).href
      );
      return "replay_hash" in game;
    }),
  ).toBe(false);
  // Register idle builders before construction starts. A later coordinate
  // snapshot can be stale by the time the browser dispatches a mouse click.
  const builders = (await actors()).filter((a) => a.kind === "Villager");
  expect(builders.length).toBeGreaterThanOrEqual(2);
  const selectWorker = async (nth: number) => {
    // Recall the original builder, even while it moves beside a foundation.
    // Both builders are Villagers, so the label alone does not show that the
    // recall took: wait for the builder's own id, or a menu opened now would
    // close when the new selection arrives a frame later.
    await page.keyboard.press(String(nth + 1));
    await expect
      .poll(async () =>
        (await actors()).filter((a) => a.selected).map((a) => a.id),
      )
      .toEqual([builders[nth]?.id]);
    await expect(page.locator("#selection-name")).toHaveText("Villager");
  };
  for (const [index, builder] of builders.slice(0, 2).entries()) {
    await page.mouse.click(builder.x, builder.y);
    await expect(page.locator("#selection-name")).toHaveText("Villager");
    await page.keyboard.press(`Control+${index + 1}`);
  }
  await selectWorker(0);
  await page.locator("#build-menu").click();
  await expect(page.locator("#build-farm")).toBeDisabled();
  await expect(page.locator("#build-house")).toContainText("25");
  const frameCount = Number(
    await page.locator("#playground").getAttribute("data-atlas-frames"),
  );
  expect(frameCount).toBeGreaterThan(0);
  expect(frameCount).toBeLessThanOrEqual(5120);
  await writeFile(
    "../.cache/client-shots/atlas.json",
    JSON.stringify({ assets, frameCount, pages: 5, atlasBytes: 83886080 }),
  );
  await page.screenshot({ path: "../.cache/client-shots/build-menu.png" });
  await page.locator("#build-house").click();
  await page.keyboard.press("Escape");
  await expect(page.locator("#scene")).toHaveAttribute("data-order-mode", "");
  await expect(page.locator("#stockpile-wood")).toHaveText("200");
  await page.locator("#build-menu").click();
  await page.locator("#build-house").click();
  await page.mouse.move(640, 360);
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-placement-valid",
    "false",
  );
  await page.mouse.click(640, 360);
  await expect(page.locator("#stockpile-wood")).toHaveText("200");
  let placed = false;
  for (const [x, y] of [
    [420, 320],
    [850, 320],
    [420, 420],
    [850, 420],
    [640, 220],
  ] as const) {
    await page.mouse.move(x, y);
    await expect(page.locator("#scene")).toHaveAttribute(
      "data-order-mode",
      "build",
    );
    await page.waitForTimeout(300);
    if (
      (await page.locator("#scene").getAttribute("data-placement-valid")) ===
      "true"
    ) {
      await page.screenshot({
        path: "../.cache/client-shots/placement-preview.png",
      });
      await page.mouse.click(x, y);
      placed = true;
      break;
    }
  }
  expect(placed).toBe(true);
  await expect(page.locator("#stockpile-wood")).toHaveText("175");
  await expect
    .poll(async () => (await actors()).some((a) => a.kind === "House"))
    .toBe(true);
  const house = (await actors()).find((a) => a.kind === "House");
  if (!house) throw new Error("House foundation missing");
  await page.mouse.click(house.x, house.y);
  await expect(page.locator("#selection-name")).toHaveText("House");
  await expect(page.locator("#building-status")).toContainText("Constructing");
  await selectWorker(0);
  await page.locator("#stop-units").click();
  await expect(page.locator("#selection-task")).toHaveText("Idle");
  await page.mouse.click(house.x, house.y, { button: "right" });
  await expect(page.locator("#selection-task")).toHaveText("Building");

  // The second builder can start the Mill while the first finishes the House.
  // The first of the given spots that is free takes the building.
  const place = async (id: "mill" | "farm", spots: [number, number][]) => {
    await selectWorker(id === "mill" ? 1 : 0);
    await page.locator("#build-menu").click();
    await page.locator(`#build-${id}`).click();
    const scene = page.locator("#scene");
    for (const [x, y] of spots) {
      await page.mouse.move(x, y);
      await expect(scene).toHaveAttribute("data-order-mode", "build");
      await page.waitForTimeout(300);
      if ((await scene.getAttribute("data-placement-valid")) === "true") {
        await page.mouse.click(x, y);
        return;
      }
    }
    throw new Error(`no free spot for the ${id}`);
  };
  const waitForCompletion = async (kind: "Mill" | "Farm") => {
    await expect
      .poll(async () => (await actors()).some((a) => a.kind === kind))
      .toBe(true);
    const foundation = (await actors()).find((a) => a.kind === kind);
    if (!foundation) throw new Error(`${kind} missing`);
    // Wildlife now occupies the map: this Farm's center has a sheep on it.
    // Select its unobstructed ground, rather than the foreground animal.
    await page.mouse.click(
      foundation.x,
      foundation.y + (kind === "Farm" ? 32 : 0),
    );
    await expect(page.locator("#selection-name")).toHaveText(kind);
    await expect(page.locator("#building-status")).toContainText("Complete", {
      timeout: 70_000,
    });
    return foundation;
  };
  await place("mill", [[900, 380]]);
  await page.mouse.click(house.x, house.y);
  await expect(page.locator("#building-panel")).toBeVisible();
  await expect(page.locator("#selection-name")).toHaveText("House");
  await expect(page.locator("#building-status")).toContainText("Constructing");
  await expect(page.locator("#building-status")).toContainText("Complete", {
    timeout: 60_000,
  });
  await expect(page.locator("#population")).toHaveText("4/10");
  await expect(page.locator("#building-hp")).toHaveText("550 / 550 HP");
  await waitForCompletion("Mill");
  // A Farm reaches five tiles down from the pointer: only the strip north-west
  // of the Town Center is explored and clear of the House and the Mill.
  await place("farm", [
    [320, 104],
    [384, 88],
    [256, 136],
  ]);

  // Keep the Mill builder on the east side for the wall. The House builder farms.
  await selectWorker(1);
  await page.locator("#build-military-menu").click();
  await page.locator("#build-palisade-wall").click();
  await page.mouse.move(1000, 210);
  await page.mouse.down();
  await page.mouse.move(1120, 150, { steps: 8 });
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-placement-valid",
    "true",
  );
  await page.mouse.up();
  const walls = async () =>
    (await actors()).filter((a) => a.kind === "PalisadeWall");
  await expect.poll(async () => (await walls()).length).toBeGreaterThan(1);
  const farm = await waitForCompletion("Farm");
  // The farm's builder helps with the wall beside it before it farms.
  // Labels disappear between segments while the builder walks to the next one.
  await expect(async () => {
    const segments = await walls();
    expect(segments.length).toBeGreaterThan(1);
    for (const segment of segments) expect(segment.hp).toBe(segment.maxHp);
  }).toPass({ timeout: 60_000 });
  await expect(page.locator("#construction-labels span")).toHaveCount(0, {
    timeout: 60_000,
  });
  await expect(page.locator("#workers-food")).toHaveText("1", {
    timeout: 15_000,
  });
  // The farm's builder can stand behind the completed farm's art.
  await selectWorker(0);
  await expect(page.locator("#selection-task")).toHaveText("Farming", {
    timeout: 60_000,
  });
  await page.locator("#stop-units").click();
  await expect(page.locator("#workers-food")).toHaveText("0");
  await page.mouse.click(farm.x, farm.y + 32, { button: "right" });
  await expect(page.locator("#selection-task")).toHaveText("Farming");
  await expect(page.locator("#workers-food")).toHaveText("1");
  await centerVillage(page, true);
  await writeFile(
    "../.cache/client-shots/village-actors.json",
    JSON.stringify(await actors()),
  );
  await page.screenshot({
    path: "../.cache/client-shots/constructed-village.png",
  });
  const queue = page.locator("#production-queue");
  await page.keyboard.press("q");
  await page.locator("#research-loom").click();
  await page.keyboard.press("q");
  await expect(queue.getByRole("button")).toHaveCount(3);
  await expect(page.locator("#stockpile-gold")).toHaveText("50");
  await queue.getByRole("button", { name: "Cancel Loom" }).click();
  await expect(queue.getByRole("button")).toHaveCount(2);
  await expect(page.locator("#stockpile-gold")).toHaveText("100");
  await queue.getByRole("button", { name: "Cancel Villager" }).last().click();
  await expect(queue.getByRole("button")).toHaveCount(1);
  await queue.getByRole("button", { name: "Cancel Villager" }).click();
  await expect(queue).toBeHidden();
});
