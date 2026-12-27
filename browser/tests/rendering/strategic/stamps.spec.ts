import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("a symbol that only moves is painted twice, then its picture is placed", async ({
  page,
}) => {
  await page.route("**/stamps-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/stamps-test");
  const seen = await page.evaluate(async () => {
    const module = "/navigation/landscape/layout/stamps.js";
    const { createStamps } = await import(module);
    const stamps = createStamps();
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 200;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Missing test context");
    let paints = 0;
    const box = { half: 10, above: 10, below: 10 };
    const paint = (
      to: CanvasRenderingContext2D,
      at: { x: number; y: number },
    ) => {
      paints++;
      to.fillStyle = "#f00";
      to.fillRect(at.x - 10, at.y - 10, 20, 20);
    };
    const frame = (key: string, x: number, unit = 2) => {
      context.setTransform(1, 0, 0, 1, 0, 0);
      context.clearRect(0, 0, 200, 200);
      context.setTransform(unit, 0, 0, unit, 0, 0);
      paints = 0;
      stamps.begin(context);
      stamps.draw(context, key, { x, y: 30, box }, paint);
      const red = (px: number) => context.getImageData(px, 60, 1, 1).data[0];
      // The first and last pixel of the symbol, and those just outside it.
      const edges = [-21, -20, 19, 20].map((dx) => red(x * unit + dx));
      return { paints, edges };
    };
    return [
      frame("a", 30),
      frame("a", 40),
      frame("a", 50),
      frame("b", 50),
      // Another size of a CSS px: painted again, not scaled.
      frame("a", 50, 1),
    ];
  });
  expect(seen.map((frame) => frame.paints)).toEqual([1, 1, 0, 1, 1]);
  for (const { edges } of seen.slice(0, 4))
    expect(edges).toEqual([0, 255, 255, 0]);
});

test("a layer on the ground is painted for a new zoom, change or place, not for a pan", async ({
  page,
}) => {
  await page.route("**/picture-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/picture-test");
  const seen = await page.evaluate(async () => {
    const module = "/navigation/landscape/layout/picture.js";
    const { createPicture } = await import(module);
    const picture = createPicture();
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 100;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Missing test context");
    let paints = 0;
    const paint = (to: CanvasRenderingContext2D, matrix: DOMMatrix) => {
      paints++;
      to.save();
      to.setTransform(matrix);
      to.fillStyle = "#f00";
      to.fillRect(0, 0, 10, 10);
      to.restore();
    };
    return [
      [2, 20, 1],
      [2, 30, 1],
      [2, 60, 1],
      [2, -10, 1],
      [2, 60, 2],
      [2, 400, 2],
      [3, 60, 2],
    ].map(([unit = 1, x = 0, revision]) => {
      context.clearRect(0, 0, 100, 100);
      paints = 0;
      const matrix = new DOMMatrix([unit, 0, 0, unit, x, 0]);
      picture.draw(context, matrix, revision, paint);
      const { data } = context.getImageData(0, 5, 100, 1);
      const red = Array.from({ length: 100 }, (_, at) => data[at * 4]);
      return [paints, red.indexOf(255), red.lastIndexOf(255)];
    });
  });
  expect(seen).toEqual([
    [1, 20, 39],
    [1, 30, 49],
    [0, 60, 79],
    [0, 0, 9],
    [1, 60, 79],
    [1, -1, -1],
    [1, 60, 89],
  ]);
});

test("a long pan paints only what comes in, and shows what a fresh painting would", async ({
  page,
}) => {
  await page.route("**/picture-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/picture-test");
  const seen = await page.evaluate(async () => {
    const module = "/navigation/landscape/layout/picture.js";
    const { createPicture } = await import(module);
    const [width, height, margin] = [300, 200, 32];
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) throw new Error("Missing test context");
    let area = 0;
    let shade = 0;
    // Every cell of ten tiles has its own colour; `shade` changes one of them.
    const paint = (
      to: CanvasRenderingContext2D,
      matrix: DOMMatrix,
      [x0 = 0, y0 = 0, x1 = 0, y1 = 0]: number[],
    ) => {
      area += (x1 - x0) * (y1 - y0);
      to.save();
      to.setTransform(matrix);
      for (let y = -20; y < 20; y++)
        for (let x = -20; x < 20; x++) {
          const blue = x === 0 && y === 0 ? shade : 0;
          to.fillStyle = `rgb(${120 + x * 6} ${120 + y * 6} ${blue})`;
          to.fillRect(x * 10, y * 10, 10, 10);
        }
      to.restore();
    };
    const picture = createPicture(margin);
    const pixels = (kept: typeof picture, x: number, y: number) => {
      context.clearRect(0, 0, width, height);
      kept.draw(context, new DOMMatrix([4, 0, 0, 4, x, y]), 1, paint);
      return new Uint32Array(
        context.getImageData(0, 0, width, height).data.buffer,
      );
    };
    // Right, down, back over the start, slantwise, and one jump off the picture.
    const path: [number, number][] = [];
    for (let at = 0; at <= 300; at += 20) path.push([at, 0]);
    for (let at = 0; at <= 200; at += 20) path.push([300, at]);
    for (let at = 0; at <= 400; at += 20) path.push([300 - at, 200 - at]);
    path.push([600, 500], [100, 100]);
    pixels(picture, 0, 0);
    let wrong = 0;
    let most = 0;
    let steps = 0;
    // A browser without the graphics card is slow to draw a canvas onto itself.
    let selfDraws = 0;
    const drawImage = Reflect.get(
      CanvasRenderingContext2D.prototype,
      "drawImage",
    );
    CanvasRenderingContext2D.prototype.drawImage = function (
      ...args: unknown[]
    ) {
      if (args[0] === this.canvas) selfDraws++;
      Reflect.apply(drawImage, this, args);
    };
    // Another layer moves the other way and is let go once.
    const other = createPicture(margin);
    for (const [at, [x, y]] of path.entries()) {
      if (at === 30) other.clear();
      other.draw(context, new DOMMatrix([4, 0, 0, 4, -x, -y]), 1, paint);
      if (at === 20) {
        shade = 255;
        picture.spoil([[0, 0, 10, 10]]);
      }
      area = 0;
      const kept = pixels(picture, x, y);
      if (at > 1 && at < path.length - 2) {
        most = Math.max(most, area);
        if (area) steps++;
      }
      // Drawn once, a picture paints straight onto the screen.
      const fresh = pixels(createPicture(margin), x, y);
      for (let i = 0; i < kept.length; i++) if (kept[i] !== fresh[i]) wrong++;
    }
    const share = most / (width * height);
    return { wrong, share, steps, of: path.length, selfDraws };
  });
  expect(seen.wrong).toBe(0);
  expect(seen.selfDraws).toBe(0);
  expect(seen.share, "no step paints a whole screen").toBeLessThan(0.7);
  expect(seen.steps).toBeGreaterThan(5);
  expect(seen.steps, "most steps paint nothing").toBeLessThan(seen.of * 0.7);
});

test("province borders leave out blocks off the screen and nothing on it", async ({
  page,
}) => {
  await page.route("**/borders-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/borders-test");
  const result = await page.evaluate(async () => {
    const module = "/navigation/landscape/provinces/borders.js";
    const { borderBlocks, exploreBorders, paintBorders } = await import(module);
    // A grid of long and short lines, the longest across several blocks.
    const lines: number[][] = [];
    for (let at = 0; at < 300; at += 6) {
      lines.push([at, 0, at, 290], [0, at, at + 1, at]);
      lines.push([at + 3, at, at + 3, at + 2]);
    }
    const draw = (blocks: { box: number[] }[], x: number, y: number) => {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 300;
      const context = canvas.getContext("2d");
      if (!context) throw new Error("Missing test context");
      const matrix = new DOMMatrix([8, 4, -8, 4, x, y]);
      paintBorders(context, matrix, blocks, 1);
      return context.getImageData(0, 0, 300, 300).data;
    };
    const blocks = borderBlocks(lines);
    exploreBorders(blocks, () => true);
    // One block without an end is never left out.
    const all = {
      path: new Path2D(),
      shown: 1,
      box: [-1e6, -1e6, 1e6, 1e6],
    };
    for (const { path } of blocks) all.path.addPath(path);
    const places = [
      [150, 0],
      [100, -700],
      [-900, -1000],
      [1100, -1100],
      [9000, 0],
    ];
    return {
      blocks: blocks.length,
      seen: places.map(([x = 0, y = 0]) => {
        const some = draw(blocks, x, y);
        const every = draw([all], x, y);
        let most = 0;
        let drawn = 0;
        for (let at = 3; at < some.length; at += 4) {
          const difference = (some[at] ?? 0) - (every[at] ?? 0);
          most = Math.max(most, Math.abs(difference));
          if (some[at]) drawn++;
        }
        // Smoothed edges may round differently in another order.
        return { same: most < 10, drawn: drawn > 0 };
      }),
    };
  });
  expect(result.blocks).toBeGreaterThan(4);
  const shown = { same: true, drawn: true };
  const outside = { same: true, drawn: false };
  expect(result.seen).toEqual([shown, shown, shown, shown, outside]);
});

test("a new road is painted into the kept picture, which stays the same canvas", async ({
  page,
}) => {
  await page.route("**/roads-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/roads-test");
  const seen = await page.evaluate(async () => {
    const module = "/navigation/roads.js";
    const { createRoads } = await import(module);
    const size = Object.getOwnPropertyDescriptor(
      HTMLCanvasElement.prototype,
      "width",
    );
    if (!size?.set) throw new Error("Missing canvas width");
    let sized = 0;
    let built = 0;
    const set = size.set;
    Object.defineProperty(HTMLCanvasElement.prototype, "width", {
      ...size,
      set(value) {
        sized++;
        set.call(this, value);
      },
    });
    const NativePath = Path2D;
    window.Path2D = class extends NativePath {
      constructor() {
        super();
        built++;
      }
    } as typeof Path2D;
    const canvas = document.createElement("canvas");
    canvas.width = 400;
    canvas.height = 300;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Missing test context");
    // The plane of the far view: a turned and flattened grid of tiles.
    const matrix = new DOMMatrix([0.7, 0.35, -0.7, 0.35, 200.3, 20.6]);
    const pixels = (roads: ReturnType<typeof createRoads>) => {
      context.resetTransform();
      context.fillRect(0, 0, 400, 300);
      roads.draw(context, matrix);
      return context.getImageData(0, 0, 400, 300).data;
    };
    // Three tiles wide: one alone is thinner than a pixel here, and an own
    // road, drawn faintly, would come and go within the tolerance below.
    const line = (y: number, from: number, to: number) =>
      Array.from({ length: (to - from) * 3 }, (_, at) => {
        const x = from + Math.floor(at / 3);
        const row = y + (at % 3);
        return [x, row, x + 1, row + 1];
      }).flat();
    // Clipping rounds the smooth edge of a line a little differently.
    const apart = (a: Uint8ClampedArray, b: Uint8ClampedArray) =>
      a.filter((value, at) => Math.abs(value - (b[at] ?? 0)) > 30).length;
    const theirs = [...line(40, 0, 600), ...line(300, 0, 600)];
    const own = line(120, 0, 500);
    const roads = createRoads();
    const steps = [
      [theirs, own],
      [[...theirs, ...line(200, 240, 270)], own],
      [theirs, own],
      [theirs, line(120, 0, 300)],
      // Far from the screen: nothing to paint.
      [[...theirs, ...line(9000, 9000, 9001)], line(120, 0, 300)],
    ];
    const out = [];
    let before = new Uint8ClampedArray(400 * 300 * 4);
    for (const rows of steps) {
      built = sized = 0;
      roads.set(rows);
      const blocks = built;
      if (rows === steps[0]) pixels(roads);
      const mended = pixels(roads);
      const canvases = sized;
      const fresh = createRoads();
      fresh.set(rows);
      pixels(fresh);
      const whole = pixels(fresh);
      out.push({
        blocks,
        canvases,
        changed: apart(before, whole) > 0,
        wrong: apart(mended, whole),
      });
      before = whole;
    }
    return out;
  });
  expect(seen).toEqual([
    { blocks: 8, canvases: 1, changed: true, wrong: 0 },
    { blocks: 2, canvases: 0, changed: true, wrong: 0 },
    { blocks: 2, canvases: 0, changed: true, wrong: 0 },
    { blocks: 1, canvases: 0, changed: true, wrong: 0 },
    { blocks: 1, canvases: 0, changed: false, wrong: 0 },
  ]);
});
