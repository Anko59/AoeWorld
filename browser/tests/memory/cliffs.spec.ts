import { expect } from "@playwright/test";
import { test } from "../../server.js";

test.beforeEach(async ({ page }) => {
  await page.route("**/memory-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<!doctype html><body>" }),
  );
  await page.goto("/memory-test");
});

test("strategic cliffs have a lit rim, a dark face and an open gap", async ({
  page,
}) => {
  const rows = await page.evaluate(async () => {
    const path = "/navigation/landscape/ground/paint.js";
    const { STRIDE, TEXELS, bytesOf, openLand, squarePixels } = await import(
      path
    );
    const land = openLand({ samples: 4, cells: new Uint8Array(16).fill(0x80) });
    const cells = STRIDE * STRIDE;
    const none = new Uint16Array(cells);
    const counts = { felled: none, planted: none, sown: none };
    return [0, 1, 2, 3, 4, 5].map((step) => {
      const tiles = step === 5;
      const level = tiles ? 0 : step;
      const data = new Uint8Array(bytesOf(level));
      const square = { x: 0, y: 0, level, tiles, data, sides: [4096, 4096] };
      const blank = squarePixels(square, land, counts);
      for (let y = 10; y <= 20; y++) {
        for (let x = 10; x <= 12; x++) data[2 * cells + y * STRIDE + x] = 255;
      }
      // A single-sample ridge and a river sharing a coarse cell with rock.
      data[2 * cells + 16 * STRIDE + 30] = 128;
      data[cells + 15 * STRIDE + 40] = 63;
      const river = squarePixels(square, land, counts);
      data[2 * cells + 15 * STRIDE + 40] = 128;
      const pixels = squarePixels(square, land, counts);
      data[cells + 15 * STRIDE + 40] = 0;
      const dry = squarePixels(square, land, counts);
      data[cells + 15 * STRIDE + 40] = 16;
      const mixed = squarePixels(square, land, counts);
      const scale = tiles ? TEXELS : 1;
      const at = (x: number) =>
        ((15 * scale + scale - 1) * STRIDE * scale + x * scale + scale - 1) * 4;
      return [
        pixels[at(10)] > pixels[at(12)],
        pixels[at(16)] === blank[at(16)],
        tiles || pixels[at(29)] > blank[at(29)],
        pixels[at(40)] === river[at(40)],
        tiles ||
          [0, 1, 2].every((c) => {
            const i = at(40) + c;
            const expected = dry[i] + (river[i] - dry[i]) * (16 / 63) ** 0.6;
            return Math.abs(mixed[i] - expected) <= 1;
          }),
      ];
    });
  });
  for (const row of rows) expect(row).toEqual([true, true, true, true, true]);
});

test("a cliff at a square seam keeps its face in either drawing order", async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const ground = "/navigation/landscape/ground/index.js";
    const paint = "/navigation/landscape/ground/paint.js";
    const { drawSquare } = await import(ground);
    const { SIDE, STRIDE, bytesOf, openLand, paintSquare } = await import(
      paint
    );
    const land = openLand({ samples: 4, cells: new Uint8Array(16).fill(0x80) });
    const cells = STRIDE * STRIDE;
    const none = new Uint16Array(cells);
    const counts = { felled: none, planted: none, sown: none };
    const squares = [0, 1].map((x) => {
      const data = new Uint8Array(bytesOf(0));
      for (let y = 1; y <= SIDE; y++)
        data[2 * cells + y * STRIDE + (x ? 0 : SIDE)] = 255;
      return paintSquare(
        { x, y: 0, level: 0, tiles: false, data, sides: [4096, 4096] },
        land,
        counts,
      );
    });
    const draw = (order: number[]) => {
      const canvas = document.createElement("canvas");
      canvas.width = SIDE * 2;
      canvas.height = SIDE;
      const ctx = canvas.getContext("2d")!;
      for (const x of order) drawSquare(ctx, squares[x], x, 0, 1);
      return Array.from(ctx.getImageData(SIDE - 2, 16, 3, 1).data);
    };
    return [draw([0, 1]), draw([1, 0])];
  });
  expect(result[0]).toEqual(result[1]);
  expect(result[0][0]).toBeGreaterThan(result[0][4]);
  expect(result[0][7]).toBe(255);
});

test("the overview raster keeps a bright edge and a shaded face through the last ground fade", async ({
  page,
}) => {
  const tones = await page.evaluate(async () => {
    const groundPath = "/navigation/landscape/ground/index.js";
    const terrainPath = "/navigation/landscape/terrain.js";
    const { initGround } = await import(groundPath);
    const { paintTerrain } = await import(terrainPath);
    const cells = new Uint8Array(16 * 16).fill(0x80);
    for (let y = 1; y < 15; y++) {
      cells[y * 16 + 7] = 0xf0;
      cells[y * 16 + 8] = 0x05;
    }
    const raster = paintTerrain({ samples: 16, cells });
    const ground = initGround();
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 32;
    const context = canvas.getContext("2d")!;
    return [0.0008, 0.00069, 1 / 4096].map((zoom) => {
      context.clearRect(0, 0, 32, 32);
      ground.draw(context, [20000, 20000, 10000, 10000, 32, 32, zoom], () =>
        context.drawImage(raster, 0, 0),
      );
      const red = (x: number) => context.getImageData(x, 16, 1, 1).data[0];
      return red(14) > red(6) && red(17) < red(6);
    });
  });
  expect(tones).toEqual([true, true, true]);
});
