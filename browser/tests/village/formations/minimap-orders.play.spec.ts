import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { centerVillage } from "../fixtures/resources.js";
import {
  army,
  camera,
  expectAt,
  lastPing,
  mapBox,
  nativeFrame,
  outside,
  pixel,
  press,
  recordPings,
} from "./minimap.js";

const right = { button: "right" } as const;
const soldiers = [2, 3, 4, 5, 6];
const formation = 29;

for (const layout of ["letterboxed", "native", "overview"] as const) {
  test(`a right-click on the ${layout} map sends the selection there and from outside it nowhere`, async ({
    page,
  }) => {
    test.setTimeout(60_000);
    const orders = await army(page);
    if (layout === "native") await nativeFrame(page);
    if (layout === "overview") {
      await page.keyboard.press("m");
      await expect(page.locator("#minimap")).toHaveClass(/expanded/);
    }
    await recordPings(page);
    const before = await camera(page);
    const first = await pixel(page, { x: 12_000, y: 5_000 });
    await page.mouse.click(first.x, first.y, right);
    await expect.poll(() => orders.length).toBe(1);
    expect(orders[0]).toMatchObject({
      tag: formation,
      ids: soldiers,
      flags: [0, 0],
    });
    await expectAt(page, orders[0], first);
    await expect.poll(async () => (await lastPing(page))?.kind).toBe("move");
    const ping = await lastPing(page);
    expect(
      Math.hypot((ping?.x ?? NaN) - first.x, (ping?.y ?? NaN) - first.y),
    ).toBeLessThan(6);

    // A clamped point would march the army to the border of the world.
    const beyond = await outside(page, layout === "native");
    await press(page, beyond);
    // The native frame's clip path keeps a real pointer off its corners.
    if (layout !== "native")
      await page.mouse.click(beyond[0].x, beyond[0].y, right);
    const second = await pixel(page, { x: 3_000, y: 9_000 });
    await page.mouse.click(second.x, second.y, right);
    await expect.poll(() => orders.length).toBeGreaterThan(1);
    expect(orders).toHaveLength(2);
    await expectAt(page, orders[1], second);
    expect(await camera(page)).toBe(before);
  });
}

// The real server, not a frozen snapshot: it streams the units a player owns
// outside the subscribed view too, so the order must reach them.
test("a unit left far behind the camera takes the order and the server plans it", async ({
  page,
  request,
}, info) => {
  test.setTimeout(120_000);
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page, true);
  const renderer = info.project.name === "webgpu" ? "webgpu" : "webgl2";
  await page.goto(`/?play=1#zoom=.5&renderer=${renderer}`);
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await centerVillage(page);
  const scene = page.locator("#scene");
  const scout = (
    JSON.parse((await scene.getAttribute("data-actors")) ?? "[]") as {
      id: number;
      kind: string;
      x: number;
      y: number;
    }[]
  ).find((actor) => actor.kind === "Scout");
  if (!scout) throw new Error("Scout missing");
  await page.mouse.click(scout.x, scout.y);
  await expect(page.locator("#selection-name")).toContainText("Scout");

  // At this zoom the view is about forty tiles wide.
  const panel = page.locator("#minimap");
  const away = await panel.evaluate((map) => {
    const x = Number(map.dataset.cameraX) + 120;
    location.hash = `x=${x}&y=${map.dataset.cameraY}&zoom=.5`;
    return String(x);
  });
  await expect(panel).toHaveAttribute("data-camera-x", away);
  await expect(scene).toHaveAttribute("data-view-painted", "true", {
    timeout: 30_000,
  });
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "1");

  const box = await mapBox(page);
  const x = Math.round(box.x + box.width / 2);
  const y = Math.round(box.y + box.height / 2);
  await page.mouse.move(x, y);
  await page.mouse.wheel(0, -1_800);
  await expect
    .poll(async () => Number(await panel.getAttribute("data-minimap-zoom")))
    .toBeGreaterThan(4);
  const before = await camera(page);
  await page.keyboard.down("Control");
  await page.mouse.click(x + 4, y, right);
  await page.keyboard.up("Control");
  // Only the server's own queue draws this marker.
  await expect(
    page.locator(`#waypoint-markers g[data-unit="${scout.id}"]`),
  ).toHaveCount(1);
  await expect(page.locator("#selection")).toHaveAttribute("data-count", "1");
  expect(await camera(page)).toBe(before);
});
