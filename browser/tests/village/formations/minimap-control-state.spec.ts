import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { freshHud } from "../fixtures/resources.js";
import {
  type Point,
  armOrder,
  army,
  camera,
  expectAt,
  lastPing,
  outside,
  pixel,
  recordPings,
} from "./minimap.js";

const right = { button: "right" } as const;
const rally = 20;

test("minimap clicks ignore empty selection and disarm and rally for a building", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const orders = await army(page);
  const scene = page.locator("#scene");
  const selection = page.locator("#selection");
  const at = await pixel(page, { x: 11_000, y: 7_000 });
  const leftOver = async () => {
    await armOrder(page, "#attack-move-units", "attack-move");
    await page.keyboard.press("h");
    await expect(selection).toHaveAttribute("data-kind", "TownCenter");
  };
  await recordPings(page);
  await page.keyboard.press("Control+1");
  await page.keyboard.press("Escape");
  await expect(selection).toHaveAttribute("data-count", "0");
  await page.mouse.click(at.x, at.y, right);
  await freshHud(page);
  expect(orders).toHaveLength(0);
  expect(await lastPing(page)).toBeUndefined();
  await page.keyboard.press("1");
  await expect(selection).toHaveAttribute("data-count", "5");
  const before = await camera(page);
  // Outside the world an armed left press neither orders nor jumps.
  await armOrder(page, "#attack-move-units", "attack-move");
  const [beyond] = await outside(page, false);
  await page.mouse.click(beyond.x, beyond.y);
  await freshHud(page);
  expect(await camera(page)).toBe(before);

  await leftOver();
  await page.mouse.click(at.x, at.y);
  await expect.poll(() => camera(page)).not.toBe(before);
  await expect(scene).toHaveAttribute("data-order-mode", "");

  await page.keyboard.press("1");
  await expect(selection).toHaveAttribute("data-count", "5");
  await leftOver();
  const buildingCamera = await camera(page);
  const next = await pixel(page, { x: 10_800, y: 7_200 });
  for (const [index, target] of [at, next].entries()) {
    await page.mouse.click(target.x, target.y, right);
    await expect.poll(() => orders.length).toBe(index + 1);
    // The fixture's Town Center has id 1; target variant 0 is the ground.
    expect(orders[index]).toMatchObject({ tag: rally, ids: [1], extra: [0] });
    await expectAt(page, orders[index], target);
    await expect(scene).toHaveAttribute("data-order-mode", "");
    expect(await lastPing(page)).toBeUndefined();
    expect(await camera(page)).toBe(buildingCamera);
  }
});

test("a right-click on the map cancels a far-view production destination and orders nothing", async ({
  page,
}) => {
  test.setTimeout(90_000);
  const orders = await army(page);
  await page.evaluate(() => {
    location.hash = "x=8192.5&y=8192.5&zoom=.04";
  });
  const html = page.locator("html");
  await expect(html).toHaveAttribute("data-lod", /^(map|markers)$/);
  // The first far view slides the minimap in; measure it afterwards.
  await page.waitForFunction(
    () => sessionStorage.getItem("aoeworld.cockpit-reveal") !== null,
  );
  await expect(html).not.toHaveAttribute("data-cockpit-reveal", /.+/, {
    timeout: 15_000,
  });
  const destination = page.locator("#units-here-destination");
  await expect(destination).toBeEnabled();
  await destination.evaluate((button) => (button as HTMLButtonElement).click());
  await expect(destination).toHaveAttribute("aria-pressed", "true");
  const at = await pixel(page, { x: 11_000, y: 7_000 });
  await page.mouse.click(at.x, at.y, right);
  await expect(destination).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator("#units-here-status")).toHaveText(
    "Order cancelled.",
  );
  // The selection is kept, so the next press is an order: the only one.
  await page.mouse.click(at.x, at.y, right);
  await expect.poll(() => orders.length).toBeGreaterThan(0);
  expect(orders).toHaveLength(1);
  await expectAt(page, orders[0], at);
});

test("at most eight map pings are drawn and the oldest go first", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await army(page);
  const points: Point[] = [];
  for (let x = 1_500; points.length < 10; x += 1_300)
    points.push(await pixel(page, { x, y: 8_000 }));
  // Counted in the task that draws them: a ping is gone in a moment.
  const drawn = await page.evaluate((points) => {
    for (const { x, y } of points)
      document.getElementById("minimap-map")?.dispatchEvent(
        new PointerEvent("pointerdown", {
          bubbles: true,
          cancelable: true,
          button: 2,
          ctrlKey: true,
          clientX: x,
          clientY: y,
        }),
      );
    const pings = Array.from(
      document.querySelectorAll("[data-minimap-ping]"),
      (node) => {
        const box = node.getBoundingClientRect();
        return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
      },
    );
    const near = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y) < 3;
    return points.map(
      (point) => pings.filter((ping) => near(ping, point)).length,
    );
  }, points);
  expect(drawn).toEqual([0, 0, 1, 1, 1, 1, 1, 1, 1, 1]);
});

test("a map ping names its order, ends by itself and is cleared by Stop", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await army(page);
  await recordPings(page);
  const at = await pixel(page, { x: 11_000, y: 7_000 });
  await page.mouse.click(at.x, at.y, right);
  await expect.poll(async () => (await lastPing(page))?.kind).toBe("move");
  await expect(page.locator("[data-minimap-ping]")).toHaveCount(0, {
    timeout: 3_000,
  });
  await page
    .locator("#attack-move-units")
    .evaluate((button) => (button as HTMLButtonElement).click());
  // Stop in the same task as the ping, however slow this machine draws.
  await page.evaluate(() => {
    new MutationObserver((_records, observer) => {
      const pings = () => document.querySelectorAll("[data-minimap-ping]");
      const kind = pings()[0]?.getAttribute("data-minimap-ping");
      if (kind === undefined) return;
      observer.disconnect();
      document.getElementById("stop-units")?.click();
      Reflect.set(window, "stoppedPings", [kind, pings().length]);
    }).observe(document.body, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ["data-minimap-ping"],
    });
  });
  await page.mouse.click(at.x, at.y, right);
  await expect
    .poll(() => page.evaluate(() => Reflect.get(window, "stoppedPings")))
    .toEqual(["attack-move", 0]);
});
