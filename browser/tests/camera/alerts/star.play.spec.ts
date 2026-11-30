import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import type { Still } from "../still-map.js";
import {
  type Place,
  alertMap,
  expectStars,
  hit,
  present,
  run,
  spot,
  zoomIn,
  zoomed,
} from "./alert-page.js";

/** The minimap zoomed 8 times around a place and the px of that place. */
async function closeUp(page: Page, [x, y]: Place) {
  const camera: Place = [x - 40, y + 30];
  await zoomIn(page, 8, camera);
  return { camera, at: (place: Place) => zoomed(page, place, 8, camera) };
}

/** The world point that Space asks the camera for. */
async function spaceTarget(page: Page): Promise<Place> {
  await page.keyboard.press("Space");
  const hash = await page.evaluate(() => location.hash.slice(1));
  const target = new URLSearchParams(hash);
  return [Number(target.get("x")), Number(target.get("y"))];
}

test("a battle that is over never swallows a new attack, however late its timer is", async ({
  page,
}) => {
  await alertMap(page, "native");
  const { world } = await spot(page, 0, 20);
  const { camera, at } = await closeUp(page, world);
  await hit(page, world);
  await run(page, 50, camera);
  await expectStars(page, [await at(world)]);
  // A throttled page: eleven seconds pass and no timer runs.
  await page.evaluate(() => {
    for (const clock of [performance, Date]) {
      const now = clock.now.bind(clock);
      Reflect.set(clock, "now", () => now() + 11_000);
    }
  });
  const fresh: Place = [world[0] + 16, world[1]];
  await hit(page, fresh);
  await present(page, camera);
  await expectStars(page, [await at(fresh)]);
  expect(await spaceTarget(page)).toEqual(fresh);
});

test("a left click within 6 px of a star jumps exactly to it, a right click orders on the land", async ({
  page,
}) => {
  await alertMap(page, "native");
  await page.evaluate(() => {
    const presses: [number, number, boolean][] = [];
    Reflect.set(window, "presses", presses);
    const navigation = Reflect.get(window, "aoeNavigation") as {
      bindOrders(send: (x: number, y: number, left: boolean) => number): void;
    };
    navigation.bindOrders((x, y, left) => {
      presses.push([x, y, left]);
      return left ? 0 : 1;
    });
  });
  const jump = () =>
    page.evaluate(() => (Reflect.get(window, "still") as Still).jump());
  const { x, y, world } = await spot(page, 40, 10);
  await hit(page, world);
  await run(page, 50);
  await expectStars(page, [{ x, y }]);

  for (const [across, down] of [
    [0, 0],
    [6, 0],
    [0, -5],
    [-4, 4],
  ] as const) {
    await page.mouse.click(x + across, y + down);
    expect(await jump(), `${across}, ${down} px off`).toEqual(world);
  }
  const land = await spot(page, 50, 10);
  expect(land.x - x).toBe(10);
  await page.mouse.click(land.x, land.y);
  const [right, below] = await jump();
  expect(right).toBeCloseTo(land.world[0], 3);
  expect(below).toBeCloseTo(land.world[1], 3);

  const beside = await spot(page, 46, 10);
  await page.mouse.click(beside.x, beside.y, { button: "right" });
  expect(await jump()).toEqual([NaN, NaN]);
  const last = await page.evaluate(() =>
    (Reflect.get(window, "presses") as [number, number, boolean][]).at(-1),
  );
  expect(last?.[0]).toBeCloseTo(beside.world[0], 3);
  expect(last?.[1]).toBeCloseTo(beside.world[1], 3);
  expect(last?.[2]).toBe(false);
});

test("Space jumps to the latest alert and keeps the zoom", async ({ page }) => {
  await alertMap(page, "native");
  const hash = () => page.evaluate(() => location.hash);
  await page.keyboard.press("Space");
  expect(await hash()).toBe("");
  const first = await spot(page, -60, 0);
  const last = await spot(page, 60, 10);
  for (const place of [first, last]) {
    await hit(page, place.world);
    await run(page, 1_000);
  }
  await expectStars(page, [first, last]);
  await page.keyboard.press("Space");
  const target = new URLSearchParams((await hash()).slice(1));
  expect(Number(target.get("x"))).toBeCloseTo(last.world[0], 3);
  expect(Number(target.get("y"))).toBeCloseTo(last.world[1], 3);
  expect(Number(target.get("zoom"))).toBe(1);
});
