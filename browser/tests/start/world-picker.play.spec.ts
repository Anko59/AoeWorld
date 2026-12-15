import { expect, type Locator, type Page } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { setup, skirmish } from "./skirmish.js";

async function drag(page: Page, target: Locator, dx: number, dy: number) {
  const box = await target.boundingBox();
  if (!box) throw new Error("Missing map selection control");
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y + dy, { steps: 5 });
  await page.mouse.up();
}

test("a dragged and resized geographic square is estimated and becomes the active map", async ({
  page,
  request,
}) => {
  test.setTimeout(90_000);
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  // Enable the opponent field, then play the selected map solo on the real server.
  await skirmish(page, []);
  await setup(page);
  await expect(page.locator("[data-preset]")).toHaveCount(0);
  const latitude = page.getByLabel("Starting latitude");
  const longitude = page.getByLabel("Starting longitude");
  await expect(latitude).not.toBeEditable();
  await expect(longitude).not.toBeEditable();
  await page.getByLabel("Map size", { exact: true }).selectOption("30");
  await drag(page, page.locator("#world-selection-center"), 10, 8);
  await expect(latitude).not.toHaveValue("48.8566");
  await expect(longitude).not.toHaveValue("2.3522");
  const movedLatitude = await latitude.inputValue();
  await drag(page, page.locator('[data-corner="se"]'), 20, 20);
  await expect(latitude).not.toHaveValue(movedLatitude);
  await expect(page.getByLabel("Map size", { exact: true })).not.toHaveValue(
    "30",
  );

  const estimate = page.locator("#skirmish-estimate");
  await page.getByLabel("AI opponents").fill("3");
  const distance = page.locator("#enemy-distance");
  await expect(distance).toHaveText(/^Mean nearest enemy start: ~[\d,]+ tiles/);
  const threeOpponents = await distance.innerText();
  await page.getByLabel("AI opponents").fill("1");
  await expect(distance).toHaveText(/^Mean nearest enemy start: ~[\d,]+ tiles/);
  expect(await distance.innerText()).not.toBe(threeOpponents);
  const scale = page.getByLabel("Map compression");
  const tilesAt30 = await page.locator("#map-tiles").innerText();
  await scale.fill("60");
  await expect(page.locator("#map-tiles")).toHaveText(/[\d,]+ × [\d,]+ tiles/);
  expect(await page.locator("#map-tiles").innerText()).not.toBe(tilesAt30);
  await expect(estimate).toContainText("Villager");

  await page.getByLabel("AI opponents").fill("0");
  await expect(page.locator("#enemy-distance")).toHaveText("No opponents");
  const accepted = page.waitForResponse(
    (response) =>
      new URL(response.url()).pathname === "/maps/jobs" &&
      response.request().method() === "POST",
  );
  await page.getByRole("button", { name: "Start Game", exact: true }).click();
  const jobResponse = await accepted;
  expect(jobResponse.ok()).toBeTruthy();
  const picked = jobResponse.request().postDataJSON();
  expect(picked).toMatchObject({
    center_latitude_e7: Math.round(Number(await latitude.inputValue()) * 1e7),
    center_longitude_e7: Math.round(Number(await longitude.inputValue()) * 1e7),
    compression: { numerator: 60, denominator: 1 },
  });
  expect(picked.requested_side_meters).toBeGreaterThan(30_000);
  await expect(page.locator("#start-sequence")).toBeHidden({ timeout: 60_000 });
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-view-painted",
    "true",
  );
  const hash = await page.locator("#minimap").getAttribute("data-map-hash");
  const packageResponse = await request.get(`/maps/${hash}`);
  expect(packageResponse.ok()).toBeTruthy();
  expect(await packageResponse.json()).toMatchObject({
    request: {
      center_latitude_e7: picked.center_latitude_e7,
      center_longitude_e7: picked.center_longitude_e7,
      requested_side_meters: picked.requested_side_meters,
      compression: picked.compression,
    },
    estimate: { tiles_per_side: Math.ceil(picked.requested_side_meters / 120) },
  });
});

test("wheel zooms the picker view without moving the selection", async ({
  page,
}) => {
  await gameAssets(page);
  await setup(page);
  await expect(page.locator("[data-preset]")).toHaveCount(0);
  await expect(page.locator("#locator-zoom-in, #locator-zoom-out")).toHaveCount(
    0,
  );
  const latitude = page.getByLabel("Starting latitude");
  const longitude = page.getByLabel("Starting longitude");
  const latBefore = await latitude.inputValue();
  const lonBefore = await longitude.inputValue();
  const boxBefore = await page
    .locator("#world-selection-box")
    .getAttribute("d");
  const backdropBefore = await page
    .locator("#locator-backdrop")
    .getAttribute("transform");
  const mapBox = await page.locator("#world-picker").boundingBox();
  if (!mapBox) throw new Error("Missing world picker");
  await page.mouse.move(
    mapBox.x + mapBox.width / 2,
    mapBox.y + mapBox.height / 2,
  );
  await page.mouse.wheel(0, -600);
  await expect
    .poll(async () =>
      page.locator("#locator-backdrop").getAttribute("transform"),
    )
    .not.toBe(backdropBefore);
  expect(await page.locator("#world-selection-box").getAttribute("d")).not.toBe(
    boxBefore,
  );
  await expect(latitude).toHaveValue(latBefore);
  await expect(longitude).toHaveValue(lonBefore);
});

test("the picker can estimate a regional side greater than 10,000 km", async ({
  page,
}) => {
  await gameAssets(page);
  await setup(page);
  await page.getByLabel("Map size", { exact: true }).selectOption("1920");
  const map = page.getByRole("group", { name: "World map" });
  const estimate = page.waitForResponse(
    (response) =>
      new URL(response.url()).pathname === "/maps/estimate" &&
      response.request().postDataJSON()?.requested_side_meters > 10_000_000,
  );
  for (let step = 0; step < 18; step++) await map.press("Shift+ArrowUp");
  expect((await estimate).ok()).toBeTruthy();
  await expect(page.locator("#map-tiles")).toHaveText(/[\d,]+ × [\d,]+ tiles/);
});

test("whole world selects the full geographic boundary at a playable compression", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  await setup(page);
  const estimate = page.waitForResponse(
    (response) =>
      new URL(response.url()).pathname === "/maps/estimate" &&
      response.request().postDataJSON()?.requested_side_meters === 20_000_000,
  );
  await page.getByLabel("Map size", { exact: true }).selectOption("20000");
  await expect(page.getByLabel("Starting latitude")).toHaveValue("0");
  await expect(page.getByLabel("Starting longitude")).toHaveValue("0");
  await expect(page.getByLabel("Map compression")).toHaveValue("240");
  await expect(page.locator("#chosen-location")).toHaveText("Whole world");
  await expect(page.locator("#world-selection-box")).toHaveAttribute(
    "d",
    "M0,0L720,0L720,360L0,360Z",
  );
  await expect(page.locator('[data-corner="se"]')).toBeHidden();
  await expect(page.locator("#locator-zoom-in, #locator-zoom-out")).toHaveCount(
    0,
  );
  expect(await (await estimate).json()).toMatchObject({
    tiles_per_side: 41_667,
  });
  const larger = page.waitForResponse(
    (response) =>
      new URL(response.url()).pathname === "/maps/estimate" &&
      response.request().postDataJSON()?.requested_side_meters === 22_000_000,
  );
  await page.getByRole("group", { name: "World map" }).press("Shift+ArrowUp");
  expect(await (await larger).json()).toMatchObject({
    tiles_per_side: 45_834,
  });
  await expect(page.locator("#chosen-location")).toHaveText("Whole world");
  await page.reload();
  await page
    .getByRole("button", { name: "Single Player", exact: true })
    .click();
  await expect(page.getByLabel("Map size", { exact: true })).toHaveValue(
    "22000",
  );
  await page.getByLabel("Map size", { exact: true }).selectOption("480");
  await expect(page.getByLabel("Map size", { exact: true })).toHaveValue("480");
  await expect(page.locator("#chosen-location")).toHaveText("Custom location");
});

test("world view places a new region, and the keyboard can move and resize it", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  await setup(page);
  await page.getByRole("button", { name: "World view" }).click();
  const map = page.getByRole("group", { name: "World map" });
  const bounds = await map.boundingBox();
  if (!bounds) throw new Error("Missing world map");
  await map.click({ position: { x: bounds.width / 4, y: bounds.height / 3 } });
  const longitude = page.getByLabel("Starting longitude");
  const placed = Number(await longitude.inputValue());
  expect(placed).toBeGreaterThan(-92);
  expect(placed).toBeLessThan(-88);
  await map.press("ArrowRight");
  const moved = await longitude.inputValue();
  expect(Number(moved)).toBeGreaterThan(-90);
  await map.press("Shift+ArrowUp");
  const size = page.getByLabel("Map size", { exact: true });
  await expect(size).toHaveValue("528");
  await page.reload();
  await page
    .getByRole("button", { name: "Single Player", exact: true })
    .click();
  await expect(longitude).toHaveValue(moved);
  await expect(size).toHaveValue("528");
});

test("the setup form makes the atlas and game controls fit at desktop sizes", async ({
  page,
}) => {
  await gameAssets(page);
  await page.setViewportSize({ width: 1920, height: 1080 });
  await setup(page);
  for (const [width, height] of [
    [1920, 1080],
    [2560, 1440],
  ] as const) {
    await page.setViewportSize({ width, height });
    const form = page.locator("#skirmish-form");
    const atlas = page.getByRole("group", { name: "World map" });
    const start = page.getByRole("button", { name: "Start Game", exact: true });
    const formBox = await form.boundingBox();
    const atlasBox = await atlas.boundingBox();
    if (!formBox || !atlasBox) throw new Error("Missing setup geometry");
    expect(formBox.width).toBeGreaterThan(width * 0.85);
    expect(formBox.height).toBeGreaterThan(height * 0.72);
    expect(formBox.y).toBeGreaterThanOrEqual(0);
    expect(formBox.y + formBox.height).toBeLessThanOrEqual(height);
    expect(atlasBox.width).toBeGreaterThan(width * 0.42);
    await expect(start).toBeInViewport({ ratio: 1 });
    await expect(atlas).toBeInViewport({ ratio: 1 });
    await expect(page.getByLabel("Map compression")).toHaveCSS(
      "font-size",
      "16px",
    );
  }
});
