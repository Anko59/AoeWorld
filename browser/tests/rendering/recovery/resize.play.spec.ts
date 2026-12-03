import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { fiveVillagerFixture } from "../../village/fixtures/village.js";
import { freshHud } from "../../village/fixtures/resources.js";
import { forceWebGl } from "../backends.js";
import { bluePixels } from "../play-pixels.js";

test("WebGPU retires the old canvas surface before changing both viewport dimensions", async ({
  page,
}) => {
  await gameAssets(page, true);
  await page.addInitScript(() => {
    type Context = { canvas: HTMLCanvasElement; unconfigure(): void };
    const prototype = Reflect.get(window, "GPUCanvasContext")
      .prototype as Context;
    const unconfigure = prototype.unconfigure;
    prototype.unconfigure = function () {
      if (this.canvas.id === "scene")
        Reflect.set(window, "surface-retired-at", [
          this.canvas.width,
          this.canvas.height,
        ]);
      unconfigure.call(this);
    };
  });
  await page.goto("/?play=1");
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-renderer",
    "webgpu",
  );
  await expect(page.locator("#connection")).toHaveText("connected");
  const scene = page.locator("#scene");
  await expect.poll(() => bluePixels(scene)).toBeGreaterThan(10);
  const old = await scene.evaluate((canvas: HTMLCanvasElement) => {
    Reflect.deleteProperty(window, "surface-retired-at");
    return [canvas.width, canvas.height];
  });
  await page.setViewportSize({ width: 1024, height: 760 });
  await expect(scene).toHaveAttribute("width", "1024");
  await expect
    .poll(() =>
      page.evaluate(() => Reflect.get(window, "surface-retired-at") as unknown),
    )
    .toEqual(old);
  await expect.poll(() => bluePixels(scene)).toBeGreaterThan(10);
});

test("minimap reports the camera used by a 100 ms pan frame", async ({
  page,
}) => {
  await forceWebGl(page);
  await gameAssets(page, true);
  await fiveVillagerFixture(page);
  await page.goto("/?play=1#x=8192&y=8192&zoom=1");
  await expect(page.locator("#population")).toHaveText("6/10");
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-renderer",
    "webgl2",
  );
  await freshHud(page);
  const result = await page.evaluate(async () => {
    const navigation = Reflect.get(window, "aoeNavigation") as {
      frame(state: Float64Array): Float64Array;
    };
    const frame = navigation.frame;
    type PanFrame = {
      firstPan: number;
      pan: number;
      expected: [number, number];
    };
    let firstPan: number | undefined;
    let finish!: (result: PanFrame) => void;
    const heldFrame = new Promise<PanFrame>((resolve) => {
      finish = resolve;
    });
    // At the 100 ms cap, the first frame includes the keydown impulse.
    // Sample the next frame for the steady 160 px pan at 1600 px/s.
    navigation.frame = (state) => {
      state[9] = 100;
      const output = frame(state);
      const pan = output[0] ?? 0;
      const expected: [number, number] = [
        (state[2] ?? NaN) + pan / 128,
        (state[3] ?? NaN) - pan / 128,
      ];
      // Both DOM readouts are published before the frame callback returns.
      if (firstPan === undefined) firstPan = pan;
      else finish({ firstPan, pan, expected });
      return output;
    };
    document.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }),
    );
    try {
      const held = await heldFrame;
      const minimap = document.getElementById("minimap");
      const position = document.getElementById("world-position");
      if (!minimap || !position) throw new Error("Missing camera readouts");
      return {
        camera: [
          Number(minimap.dataset.cameraX),
          Number(minimap.dataset.cameraY),
        ] as const,
        rendered: (position.textContent ?? "").split(",").map(Number),
        ...held,
      };
    } finally {
      document.dispatchEvent(
        new KeyboardEvent("keyup", { key: "ArrowRight", bubbles: true }),
      );
      navigation.frame = frame;
    }
  });
  const { camera, rendered, firstPan, pan, expected } = result;
  expect(firstPan).toBe(176);
  expect(pan).toBe(160);
  const offset = (camera[0] - expected[0] - (camera[1] - expected[1])) * 64;
  expect(Math.abs(offset)).toBeLessThan(1.5);
  expect(rendered).toHaveLength(2);
  expect(rendered[0]).toBeGreaterThan(8192);
  for (const [axis, coordinate] of camera.entries()) {
    const actual = rendered[axis];
    if (actual === undefined) throw new Error("Missing rendered coordinate");
    // The render loop's coordinate readout rounds to one decimal place.
    expect(Math.abs(coordinate - actual)).toBeLessThan(0.051);
  }
});
