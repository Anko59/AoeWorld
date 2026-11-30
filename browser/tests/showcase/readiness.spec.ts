import { expect } from "@playwright/test";
import { test } from "../../server.js";

const readiness = await import(
  new URL(
    "../../../crates/harness/src/ship/compare/capture/readiness.mjs",
    import.meta.url,
  ).href
);

const hooks = `<div id="connection">connected</div>
<div id="playground" data-renderer="webgl2"></div>
<div id="minimap" data-camera-x="100" data-camera-y="100" data-zoom="1" data-map-hash="map"></div>
<canvas id="scene" data-chunks-pending="0" data-chunks-failed="0" data-frame="1"></canvas>`;
const view = { x: 100, y: 100, zoom: 1 };

test("showcase adapts its settle window to slow frames", async ({ page }) => {
  await page.setContent(hooks);
  await page.evaluate(() => {
    const scene = document.getElementById("scene");
    if (!scene) throw new Error("missing scene hook");
    for (let i = 1; i <= 4; i++) {
      setTimeout(() => {
        scene.dataset.frame = String(i + 1);
      }, i * 500);
    }
  });
  const result = await readiness.waitForView(page, view);
  expect(readiness.windowMs(result.history)).toBeGreaterThanOrEqual(1900);
  expect(result.history.at(-1).frame).toBe(5);
});

test("wrong cameras and failed chunks cannot settle successfully", async ({
  page,
}) => {
  await page.setContent(hooks);
  const sample = await readiness.sample(page);
  expect(readiness.landed([sample], { ...view, x: 101 })).toBe(false);
  const failed = { ...sample, failed: 1 };
  expect(readiness.quiet([failed, { ...failed, at: failed.at + 5000 }])).toBe(
    false,
  );
});
