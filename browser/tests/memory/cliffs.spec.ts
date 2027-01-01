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
      const ctx = canvas.getContext("2d");
      if (!ctx) throw new Error("Missing ground canvas context");
      for (const x of order) drawSquare(ctx, squares[x], x, 0, 1);
      return Array.from(ctx.getImageData(SIDE - 2, 16, 3, 1).data);
    };
    return [draw([0, 1]), draw([1, 0])] as const;
  });
  expect(result[0]).toEqual(result[1]);
  const face = result[0][4];
  if (face === undefined) throw new Error("Missing cliff face pixel");
  expect(result[0][0]).toBeGreaterThan(face);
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
    const paintPath = "/navigation/landscape/ground/paint.js";
    const { STRIDE, bytesOf } = await import(paintPath);
    // A ridge transverse to the screen. The raster samples every 128 tiles,
    // the coarsest ground square samples every 16.
    const cells = new Uint8Array(16 * 16).fill(0x80);
    for (let y = 1; y < 15; y++) {
      cells[y * 16 + 14 - y] = 0xf0;
      cells[y * 16 + 16 - y] = 0x05;
    }
    const raster = paintTerrain({ samples: 16, cells });
    const data = new Uint8Array(bytesOf(4));
    for (let y = 1; y <= 128; y++)
      data[2 * STRIDE * STRIDE + y * STRIDE + 129 - y] = 255;
    window.fetch = async () =>
      ({ ok: true, arrayBuffer: async () => data.buffer }) as Response;
    const ground = initGround();
    ground.reset("ridge");
    ground.raster({ samples: 16, cells });
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 256;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Missing ground canvas context");
    const frames = [];
    for (const zoom of [0.0012, 0.0008, 0.00069, 1 / 4096]) {
      const state = [2048, 2048, 1024, 1024, 256, 256, zoom];
      ground.prepare(state, performance.now());
      await Promise.resolve();
      await Promise.resolve();
      ground.prepare(state, performance.now());
      context.resetTransform();
      context.clearRect(0, 0, 256, 256);
      const h = 32 * zoom;
      context.setTransform(2 * h, h, -2 * h, h, 128, 128 - 2048 * h);
      let base = false;
      const drawn = ground.draw(context, state, () => {
        base = true;
        context.drawImage(raster, 0, 0, 2048, 2048);
      });
      const red = (y: number) =>
        new DataView(context.getImageData(128, y, 1, 1).data.buffer).getUint8(
          0,
        );
      const plain = red(128 - Math.round(1024 * h));
      const range = Array.from({ length: 2 * Math.ceil(220 * h) }, (_, i) =>
        red(128 - Math.ceil(220 * h) + i),
      );
      frames.push([
        drawn,
        base,
        Math.max(...range) > plain,
        Math.min(...range) < plain,
      ]);
    }
    return frames;
  });
  expect(tones).toEqual([
    [1, false, true, true],
    [1, true, true, true],
    [0, true, true, true],
    [0, true, true, true],
  ]);
});
