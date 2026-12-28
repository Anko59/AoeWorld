import { expect } from "@playwright/test";
import { test } from "../../../server.js";

const TILES = 512;
const STRIDE = 130;
const LAND = 66;

// A map of open grass: a wood west of tile 300, a lake south of tile 300, bare
// soil east of tile 320, and the same counted per sample as the server does.
// Squares of up to four tiles a sample tell the kind of open land.
function counted(level: number, x: number, y: number): Buffer {
  const land = level <= 2 ? LAND * LAND : 0;
  const bytes = Buffer.alloc(STRIDE * STRIDE * 3 + land);
  const size = 2 ** level;
  for (let at = 0; at < STRIDE * STRIDE; at++) {
    const tx = (x * 128 - 1 + (at % STRIDE)) * size;
    const ty = (y * 128 - 1 + Math.floor(at / STRIDE)) * size;
    if (tx < 0 || ty < 0 || tx >= TILES || ty >= TILES) bytes[at] = 255;
    else if (ty >= 300) bytes[STRIDE * STRIDE + at] = (1 << 6) | 63;
    else if (tx < 300) bytes[at] = 254;
  }
  for (let at = 0; at < land; at++) {
    const tx = (x * 128 + 2 * (at % LAND) - 1) * size;
    const ty = (y * 128 + 2 * Math.floor(at / LAND) - 1) * size;
    const open = tx >= 300 && ty >= 0 && ty < 300 && tx < TILES;
    // The raster's grass and soil, each plus one.
    if (open) bytes[STRIDE * STRIDE * 3 + at] = tx >= 320 ? 4 : 1;
  }
  return bytes;
}

test("the far view's ground gains detail step by step, and a felled wood shows as a clearing", async ({
  page,
}, testInfo) => {
  const asked: string[] = [];
  const workers: string[] = [];
  page.on("worker", (worker) => workers.push(new URL(worker.url()).pathname));
  await page.route("**/ground-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<canvas id="scene" style="width:1280px;height:720px"></canvas>`,
    }),
  );
  await page.route("**/maps/test/ground/**", (route) => {
    const parts = new URL(route.request().url()).pathname.split("/");
    const [level = 0, x = 0, y = 0] = parts.slice(-3).map(Number);
    asked.push(parts.slice(-3).join("/"));
    return route.fulfill({
      contentType: "application/octet-stream",
      body: counted(level, x, y),
    });
  });
  await page.goto("/ground-test");
  const seen = await page.evaluate(
    async ({ tiles }) => {
      // @ts-expect-error Served browser module.
      const g = await import("/navigation/landscape/ground/index.js");
      const steps: { step: number; share: number }[] = [];
      for (let zoom = 0.0004; zoom < 0.2; zoom *= 1.01)
        steps.push(g.detail(zoom));
      const ground = g.initGround();
      ground.reset("test");
      ground.raster({ samples: 4, cells: new Uint8Array(16).fill(0x80) });
      const canvas = document.createElement("canvas");
      canvas.width = 1280;
      canvas.height = 720;
      document.body.replaceChildren(canvas);
      const context = canvas.getContext("2d", { willReadFrequently: true });
      if (!context) throw new Error("no context");
      let based = 0;
      // Draws until the squares of this view are painted, then reads tiles.
      const look = async (zoom: number, at: [number, number], ms: number) => {
        const state = [tiles, tiles, at[0], at[1], 1280, 720, zoom, 1];
        const start = performance.now();
        let drawn = 0;
        // At least `ms`, and on a slow machine until every square is painted.
        for (;;) {
          const spent = performance.now() - start;
          if (spent > 20000 || (spent > ms && drawn > 0 && based === 0)) break;
          ground.prepare(state, performance.now());
          context.setTransform(
            64 * zoom,
            32 * zoom,
            -64 * zoom,
            32 * zoom,
            640 - (at[0] - at[1]) * 64 * zoom,
            360 - (at[0] + at[1]) * 32 * zoom,
          );
          based = 0;
          drawn = ground.draw(context, state, () => based++);
          await new Promise((r) => requestAnimationFrame(r));
        }
        return {
          drawn,
          based,
          colour: (x: number, y: number) => {
            const px = 640 + (x - at[0] - y + at[1]) * 64 * zoom;
            const py = 360 + (x - at[0] + y - at[1]) * 32 * zoom;
            const data = context.getImageData(px - 6, py - 6, 12, 12).data;
            const mean = (channel: number) =>
              data
                .filter((_, i) => i % 4 === channel)
                .reduce((sum, value) => sum + value / 144, 0);
            return { r: mean(0), g: mean(1), b: mean(2) };
          },
        };
      };
      // Far out no square is asked for or drawn.
      const load = window.fetch.bind(window);
      let asked = 0;
      window.fetch = (...request) => {
        asked++;
        return load(...request);
      };
      const out = [tiles, tiles, 256, 256, 1280, 720, 0.0005, 1];
      ground.prepare(out, performance.now());
      const whole = { drawn: ground.draw(context, out, () => based++), asked };
      const near = await look(0.12, [300, 290], 1500);
      const colours = {
        wood: near.colour(292, 285),
        grass: near.colour(308, 285),
        soil: near.colour(330, 285),
        lake: near.colour(300, 306),
      };
      const felled: number[] = [];
      for (let y = 270; y < 300; y++)
        for (let x = 280; x < 300; x++) felled.push(x, y);
      const none = new Int32Array();
      ground.felled(new Int32Array(felled), none);
      const cleared = (await look(0.12, [300, 290], 2600)).colour(292, 285);
      const afar = await look(0.02, [256, 256], 1200);
      // Read now: the next look draws over this picture.
      const far = {
        wood: afar.colour(200, 200),
        cleared: afar.colour(290, 284),
      };
      const wide = await look(0.005, [256, 256], 1200);
      const wideSoil = wide.colour(420, 150);
      // Trees the match placed on the soil, then one half of them felled.
      const planted: number[] = [];
      for (let y = 276; y < 296; y++)
        for (let x = 324; x < 348; x++) planted.push(x, y);
      ground.felled(none, none, new Int32Array(planted), none);
      const placed = (await look(0.12, [300, 290], 2600)).colour(330, 285);
      const half = planted.filter((_, i) => (planted[i - (i % 2)] ?? 0) < 336);
      ground.felled(new Int32Array(half), none, none, none);
      const chopped = await look(0.12, [300, 290], 2600);
      const trees = {
        placed,
        felled: chopped.colour(330, 285),
        standing: chopped.colour(342, 285),
      };
      return {
        steps,
        whole,
        colours,
        cleared,
        far,
        wideSoil,
        trees,
        drawn: near.drawn,
        based: near.based,
      };
    },
    { tiles: TILES },
  );
  // Zooming in only ever adds detail, and no step replaces another at once.
  for (let i = 1; i < seen.steps.length; i++) {
    const [a, b] = seen.steps.slice(i - 1, i + 1);
    if (!a || !b) throw new Error("no step");
    const rise = b.step + b.share - (a.step + a.share);
    expect(rise).toBeGreaterThanOrEqual(0);
    expect(rise).toBeLessThan(0.05);
  }
  expect(seen.steps[0], "so far out the raster says it all").toEqual({
    step: 0,
    share: 0,
  });
  expect(seen.whole).toEqual({ drawn: 0, asked: 0 });
  expect(workers).toContain("/navigation/landscape/ground/worker.js");
  expect(seen.steps.at(-1)).toEqual({ step: 5, share: 1 });
  expect(seen.drawn).toBeGreaterThan(0);
  expect(seen.based, "painted squares replace the coarse raster").toBe(0);
  const { wood, grass, lake, soil } = seen.colours;
  expect(wood.g, "a wood is darker than grass").toBeLessThan(grass.g - 30);
  expect(lake.b, "a lake is blue").toBeGreaterThan(lake.r + 40);
  // The raster knows one kind of land for a quarter of this map.
  expect(soil.r, "a patch of bare soil shows").toBeGreaterThan(grass.r + 15);
  // The raster's grass has a red of 124.
  expect(seen.wideSoil.r, "from farther away too").toBeGreaterThan(139);
  const { placed, felled, standing } = seen.trees;
  expect(placed.r, "a placed wood stands on it").toBeLessThan(soil.r - 50);
  expect(felled.r, "and shows once felled").toBeGreaterThan(placed.r + 40);
  expect(standing.r).toBeLessThan(soil.r - 50);
  // Felled: brown forest floor, where wood and grass are green, and darker
  // than bare soil.
  const brown = ({ r, g }: { r: number; g: number }) => r - g;
  expect(brown(seen.cleared)).toBeGreaterThan(brown(wood) + 30);
  expect(brown(seen.cleared)).toBeGreaterThan(brown(grass) + 30);
  expect(seen.cleared.g).toBeLessThan(grass.g - 30);
  expect(seen.cleared.r).toBeLessThan(soil.r - 15);
  expect(brown(seen.far.cleared)).toBeGreaterThan(brown(seen.far.wood) + 30);
  expect(new Set(asked).size, "each square is asked for once").toBe(
    asked.length,
  );
  await page
    .locator("canvas")
    .screenshot({ path: testInfo.outputPath("far-view-ground.png") });
});

test("the ground of a map that is not square takes its colours from its own rows", async ({
  page,
}) => {
  await page.route("**/ground-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/ground-test");
  const colours = await page.evaluate(async (stride) => {
    // @ts-expect-error Served browser module.
    const g = await import("/navigation/landscape/ground/paint.js");
    // The northern half of the picture is grass, the southern half sand.
    const cells = new Uint8Array(16).fill(0x80).fill(0x84, 8);
    const land = g.openLand({ samples: 4, cells });
    // One square of four tiles a sample, and its colour at a tile.
    const at = (height: number, tile: number) => {
      const square = {
        level: 2,
        x: 0,
        y: 0,
        tiles: false,
        sides: [512, height],
        data: new Uint8Array(stride * stride * 3),
      };
      const none = new Uint16Array(stride * stride);
      const canvas = g.paintSquare(
        square,
        land,
        none,
        none,
      ) as HTMLCanvasElement;
      const context = canvas.getContext("2d");
      if (!context) throw new Error("no context");
      const pixel = context.getImageData(26, Math.floor(tile / 4) + 1, 1, 1);
      return [...pixel.data];
    };
    return {
      grass: at(512, 20),
      sand: at(512, 480),
      north: at(256, 20),
      south: at(256, 236),
    };
  }, STRIDE);
  expect(colours.grass).not.toEqual(colours.sand);
  expect(colours.north).toEqual(colours.grass);
  expect(colours.south).toEqual(colours.sand);
});

test("the ridges of a high range catch the light and cast shade on their snow", async ({
  page,
}) => {
  await page.route("**/ground-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/ground-test");
  const [level, lit, shaded] = await page.evaluate(
    async ([stride, land]) => {
      // @ts-expect-error Served browser module.
      const g = await import("/navigation/landscape/ground/paint.js");
      const raster = g.openLand({
        samples: 4,
        cells: new Uint8Array(16).fill(0x86),
      });
      const none = new Uint16Array(stride * stride);
      // Snow is class six, told plus one; the high bits hold the light.
      return [0, 13, 3].map((light) => {
        const data = new Uint8Array(stride * stride * 3 + land * land);
        data.fill((light << 4) | 7, stride * stride * 3);
        const canvas = g.paintSquare(
          { level: 2, x: 0, y: 0, tiles: false, sides: [512, 512], data },
          raster,
          none,
          none,
        ) as HTMLCanvasElement;
        const context = canvas.getContext("2d");
        if (!context) throw new Error("no context");
        return context.getImageData(60, 60, 1, 1).data[0] ?? 0;
      });
    },
    [STRIDE, LAND] as const,
  );
  expect(lit).toBeGreaterThan(level ?? 0);
  expect(shaded).toBeLessThan((level ?? 0) - 40);
});

test("a mountain on snow shows a bright and a dark side from afar", async ({
  page,
}) => {
  await page.route("**/ground-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/ground-test");
  const [snow, bright, dark, bare, ...flat] = await page.evaluate(
    async (stride) => {
      // @ts-expect-error Served browser module.
      const g = await import("/navigation/landscape/ground/paint.js");
      const none = new Uint16Array(stride * stride);
      // Three by three samples of rock, on snow (class six) and on grass.
      const paint = (cell: number, everywhere = false) => {
        const land = g.openLand({
          samples: 4,
          cells: new Uint8Array(16).fill(cell),
        });
        const data = new Uint8Array(stride * stride * 3);
        for (let y = 60; y < 63; y++)
          data.fill(
            255,
            stride * stride * 2 + y * stride + 60,
            stride * stride * 2 + y * stride + 63,
          );
        if (everywhere) data.fill(255, stride * stride * 2);
        const canvas = g.paintSquare(
          { level: 2, x: 0, y: 0, tiles: false, sides: [512, 512], data },
          land,
          none,
          none,
        ) as HTMLCanvasElement;
        const context = canvas.getContext("2d");
        if (!context) throw new Error("no context");
        return (at: number) => context.getImageData(at, at, 1, 1).data[0] ?? 0;
      };
      const onSnow = paint(0x86);
      const rock = paint(0x80, true);
      const edges = [1, 2, 64, stride - 3, stride - 2].map(rock);
      return [onSnow(40), onSnow(60), onSnow(62), paint(0x80)(61), ...edges];
    },
    STRIDE,
  );
  expect(bright).toBeGreaterThan((dark ?? 0) + 30);
  expect(snow, "the dark side stands out from the snow").toBeGreaterThan(
    (dark ?? 0) + 30,
  );
  expect(bright, "snow lies on it").toBeGreaterThan((bare ?? 0) + 20);
  expect(new Set(flat).size, "flat rock has no seam at a square's edge").toBe(
    1,
  );
});

test("a pan over the ground shows the same as arriving there, squares that load meanwhile included", async ({
  page,
}) => {
  await page.route("**/ground-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<canvas id="scene" style="width:1280px;height:720px"></canvas>`,
    }),
  );
  await page.route("**/maps/test/ground/**", (route) => {
    const parts = new URL(route.request().url()).pathname.split("/");
    const [level = 0, x = 0, y = 0] = parts.slice(-3).map(Number);
    return route.fulfill({
      contentType: "application/octet-stream",
      body: counted(level, x, y),
    });
  });
  await page.goto("/ground-test");
  const seen = await page.evaluate(async (tiles) => {
    const land = "/navigation/landscape/ground/index.js";
    const { initGround } = await import(land);
    const module = "/navigation/landscape/layout/picture.js";
    const { createPicture } = await import(module);
    const [width, height, zoom] = [640, 360, 0.12];
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) throw new Error("no context");
    const ground = initGround();
    ground.reset("test");
    ground.raster({ samples: 4, cells: new Uint8Array(16).fill(0x80) });
    const picture = createPicture(128);
    let area = 0;
    const paint = (
      to: CanvasRenderingContext2D,
      matrix: DOMMatrix,
      [x0 = 0, y0 = 0, x1 = 0, y1 = 0]: number[],
    ) => {
      area += (x1 - x0) * (y1 - y0);
      to.save();
      to.setTransform(matrix);
      const across = ((x0 + x1) / 2 - matrix.e) / (64 * zoom);
      const down = ((y0 + y1) / 2 - matrix.f) / (32 * zoom);
      const at = [(down + across) / 2, (down - across) / 2];
      ground.draw(to, [tiles, tiles, ...at, x1 - x0, y1 - y0, zoom, 1], () => {
        to.fillStyle = "#383e3c";
        to.fillRect(0, 0, tiles, tiles);
      });
      to.restore();
    };
    const show = (kept: typeof picture, x: number, y: number) => {
      ground.prepare(
        [tiles, tiles, x, y, width, height, zoom, 1],
        performance.now(),
      );
      const [a, b] = [64 * zoom, 32 * zoom];
      const e = Math.round(width / 2 - (x - y) * a);
      const f = Math.round(height / 2 - (x + y) * b);
      kept.spoil(ground.changes());
      context.clearRect(0, 0, width, height);
      kept.draw(context, new DOMMatrix([a, b, -a, b, e, f]), 1, paint);
    };
    const wait = (ms: number) =>
      new Promise((resolve) => setTimeout(resolve, ms));
    // From one corner of the map to the wood and the lake, loading on the way.
    for (let at = 0; at <= 100; at++) {
      show(picture, 200 + at, 200 + at);
      await wait(10);
    }
    let quiet = 0;
    for (let i = 0; i < 500 && quiet < 20; i++) {
      area = 0;
      show(picture, 300, 300);
      quiet = area ? 0 : quiet + 1;
      await wait(20);
    }
    const read = () => context.getImageData(0, 0, width, height).data;
    const kept = read();
    show(createPicture(128), 300, 300);
    const fresh = read();
    let wrong = 0;
    for (let i = 0; i < kept.length; i++)
      if (Math.abs((kept[i] ?? 0) - (fresh[i] ?? 0)) > 8) wrong++;
    const colours = new Set(new Uint32Array(kept.buffer)).size;
    return { quiet, wrong, colours };
  }, TILES);
  expect(seen.quiet, "a still view paints nothing").toBe(20);
  expect(seen.wrong).toBe(0);
  expect(seen.colours, "wood, grass and lake show").toBeGreaterThan(20);
});

test("the terrain worker keeps the same pixels and drops the previous map", async ({
  page,
}) => {
  await page.route("**/ground-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/ground-test");
  const result = await page.evaluate(async (stride) => {
    const path = "/navigation/landscape/ground/";
    const { createPainter } = await import(path + "painter.js");
    const { openLand, squarePixels } = await import(path + "paint.js");
    const painter = createPainter();
    const square = {
      level: 0,
      x: 0,
      y: 0,
      tiles: true,
      sides: [512, 512],
      data: new Uint8Array(stride * stride * 3),
      due: false,
    };
    const cells = new Uint8Array(16).fill(0x80);
    const counts = () => new Uint16Array(stride * stride);
    const start = (key: string) => {
      const land = openLand({ samples: 4, cells });
      const gone = counts();
      const trees = counts();
      trees[1000] = 1;
      const expected = squarePixels(square, land, gone, trees);
      if (!painter.start(key, square, land, gone, trees))
        throw new Error("worker did not start");
      return expected;
    };
    start("first");
    painter.stop();
    const retry = square.due;
    cells.fill(0x84);
    const expected = start("second");
    for (let i = 0; i < 500; i++) {
      await new Promise((resolve) => setTimeout(resolve, 10));
      const [job] = painter.take();
      if (!job) continue;
      painter.stop();
      const pixels: Uint8ClampedArray = job.pixels;
      return {
        retry,
        key: job.key,
        same:
          pixels.length === expected.length &&
          pixels.every((v, index) => v === expected[index]),
      };
    }
    throw new Error("no painted square");
  }, STRIDE);
  expect(result).toEqual({ retry: true, key: "second", same: true });
});
