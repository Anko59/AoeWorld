import { expect } from "@playwright/test";
import { test } from "../../server.js";

test("dense holdings retain an owned snapshot without boxing a numeric signature", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const result = await page.evaluate(async () => {
    const { initHoldings } = await import(
      "/navigation/landscape/holdings.js" as string
    );
    const layer = initHoldings();
    const values = new Float64Array(20_000 * 4);
    for (let at = 0; at < values.length; at += 4)
      values.set([0, 0, 2, 0xff0000], at);
    const same = values.slice();
    let iterations = 0;
    const original = values[Symbol.iterator].bind(values);
    Object.defineProperty(values, Symbol.iterator, {
      value: function* () {
        for (const value of original()) {
          iterations++;
          yield value;
        }
      },
    });
    const first = layer.update(values);
    const canvas = document.createElement("canvas"),
      context = canvas.getContext("2d");
    if (!context) throw new Error("Canvas context missing");
    const count = layer.draw(context, () => {}, 1, true);
    values.fill(-1); // The bridge may reuse its memory after update returns.
    const retained = !layer.update(same);
    same[2] = 3;
    const changed = layer.update(same);
    layer.reset();
    const reset = layer.update(same);
    const invalid = new Float64Array([NaN, 0, 2, 0xff0000]);
    layer.update(invalid);
    const nanRetained = !layer.update(invalid.slice());
    layer.update(new Float64Array([-0, 0, 2, 0xff0000]));
    const zeroRetained = !layer.update(new Float64Array([0, 0, 2, 0xff0000]));
    return {
      first,
      count,
      retained,
      changed,
      reset,
      iterations,
      nanRetained,
      zeroRetained,
    };
  });
  expect(result.first).toBe(true);
  expect(result.count).toBe(20_000);
  expect(result.retained).toBe(true);
  expect(result.changed).toBe(true);
  expect(result.reset).toBe(true);
  expect(result.nanRetained).toBe(true);
  expect(result.zeroRetained).toBe(true);
  expect(result.iterations).toBe(0);
});

test("a pan reuses painted land, and only changed realms are painted again", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const result = await page.evaluate(async () => {
    const { initHoldings } = await import(
      "/navigation/landscape/holdings.js" as string
    );
    const canvas = document.createElement("canvas");
    canvas.width = 640;
    canvas.height = 360;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Canvas context missing");
    // Not 0.07: there the land's 2:1 border falls between two shades of a
    // software-drawn line, and rounding alone picks one or the other.
    const zoom = 0.075;
    let strokes = 0;
    const stroke = CanvasRenderingContext2D.prototype.stroke;
    CanvasRenderingContext2D.prototype.stroke = function (
      this: CanvasRenderingContext2D,
      ...path: [] | [Path2D]
    ) {
      strokes++;
      return stroke.apply(this, path as [Path2D]);
    };
    const show = (layer: typeof west, x: number) => {
      context.resetTransform();
      context.clearRect(0, 0, 640, 360);
      strokes = 0;
      layer.draw(
        context,
        () =>
          context.setTransform(
            64 * zoom,
            32 * zoom,
            -64 * zoom,
            32 * zoom,
            320 - x,
            180 - 200 * 32 * zoom,
          ),
        zoom,
        true,
      );
      return strokes;
    };
    const land = (x: number, y: number, side: number, colour: number) =>
      Array.from({ length: side }, (_, i) => [x, y + i, x + side, colour]);
    const near = land(80, 80, 40, 0x4191f5),
      far = land(400, 20, 30, 0xe0302a);
    const west = initHoldings();
    west.update([...near, ...far].flat());
    show(west, 0);
    for (let i = 0; i < 40; i++) show(west, 0);
    let panned = 0;
    for (const x of [90, 180, 90, 0, -90, 0]) panned += show(west, x);
    const kept = context.getImageData(0, 0, 640, 360).data;
    // The first frame of a new layer paints the view whole, without squares.
    const fresh = initHoldings();
    fresh.update([...near, ...far].flat());
    show(fresh, 0);
    const direct = context.getImageData(0, 0, 640, 360).data;
    let worst = 0;
    for (let i = 0; i < kept.length; i++)
      worst = Math.max(worst, Math.abs((kept[i] ?? 0) - (direct[i] ?? 0)));
    // Land that changes out of view leaves the squares in view alone.
    west.update([...near, ...far.slice(1)].flat());
    const elsewhere = show(west, 0);
    west.update([...near.slice(1), ...far.slice(1)].flat());
    const here = show(west, 0);
    CanvasRenderingContext2D.prototype.stroke = stroke;
    return { panned, worst, elsewhere, here };
  });
  expect(result.panned).toBe(0);
  expect(result.worst).toBeLessThanOrEqual(24);
  expect(result.elsewhere).toBe(0);
  expect(result.here).toBeGreaterThan(0);
});
