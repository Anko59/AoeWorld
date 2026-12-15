import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { actors } from "../fixtures/actors.js";
import { centerVillage, freshHud } from "../fixtures/resources.js";

test("shift right-click walks successive destinations and clears authoritative markers", async ({
  page,
  request,
}, info) => {
  test.setTimeout(150_000);
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page, true);
  const renderer = info.project.name === "webgpu" ? "webgpu" : "webgl2";
  await page.goto(`/?play=1#zoom=.5&renderer=${renderer}`);
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-renderer",
    renderer,
  );
  await centerVillage(page);
  const scout = (await actors(page)).find((a) => a.kind === "Scout");
  if (!scout) throw new Error("Scout missing");
  await page.mouse.click(scout.x, scout.y);
  await expect(page.locator("#selection-name")).toContainText("Scout");
  // Keep the first leg long enough to queue both turns, then zigzag
  // across clear ground on the same side of the Town Center.
  const points = [
    { x: 832, y: 424 },
    { x: 640, y: 472 },
    { x: 768, y: 488 },
  ] as const;
  // Record progress in-page: browser automation can pause across a short leg.
  // The sim replay separately pins exact visits; the browser checks ordered
  // consumption of the authoritative markers and the final snapped arrival.
  await page.evaluate(() => {
    const counts: number[] = [];
    Reflect.set(window, "waypointProgress", counts);
    new MutationObserver(() => {
      const count = document.querySelectorAll("#waypoint-markers g").length;
      if (counts.at(-1) !== count) counts.push(count);
    }).observe(document.body, { childList: true, subtree: true });
  });
  const move = ({ x, y }: (typeof points)[number]) =>
    page.mouse.click(x, y, { button: "right" });
  await move(points[0]);
  await page.keyboard.down("Control");
  await move(points[1]);
  await move(points[2]);
  await page.keyboard.up("Control");
  const markers = page.locator(`#waypoint-markers g[data-unit="${scout.id}"]`);
  await expect(markers).toHaveCount(3);
  const targets = await markers.evaluateAll((elements) =>
    elements.map((el) => {
      const matrix = (el as SVGGElement).getScreenCTM();
      if (!matrix) throw new Error("Unprojected waypoint");
      return { x: matrix.e, y: matrix.f };
    }),
  );
  expect(targets).toHaveLength(3);
  targets.forEach((target, index) => {
    const requested = points[index];
    expect(
      Math.hypot(
        target.x - (requested?.x ?? NaN),
        target.y - (requested?.y ?? NaN),
      ),
    ).toBeLessThan(18);
  });
  await page.mouse.move(1050, 200);
  await expect(page.locator("#waypoint-markers g")).toHaveCount(0, {
    timeout: 80_000,
  });
  const progress = await page.evaluate(
    () => Reflect.get(window, "waypointProgress") as number[],
  );
  expect(progress.slice(progress.indexOf(3))).toEqual([3, 2, 1, 0]);
  await freshHud(page);
  const final = (await actors(page)).find((a) => a.id === scout.id);
  const last = targets.at(-1);
  expect(
    Math.hypot(
      (final?.x ?? NaN) - (last?.x ?? NaN),
      (final?.y ?? NaN) - (last?.y ?? NaN),
    ),
  ).toBeLessThan(18);
  await page.keyboard.down("Control");
  await move(points[1]);
  await page.keyboard.up("Control");
  await expect(page.locator("#waypoint-markers g")).toHaveCount(1);
  await page.locator("#stop-units").click();
  await expect(page.locator("#waypoint-markers g")).toHaveCount(0);
});
