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

test("province borders joined into lines look like their single steps", async ({
  page,
}) => {
  await page.route("**/borders-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/borders-test");
  const result = await page.evaluate(async () => {
    const module = "/navigation/landscape/provinces/borders.js";
    const { borderBlocks, paintBorders } = await import(module);
    // The outline of a stair and one of a square, across a block's edge.
    const steps: number[][] = [];
    for (let at = 0; at < 20; at++) {
      steps.push([50 + at, 50 + at, 51 + at, 50 + at]);
      steps.push([51 + at, 50 + at, 51 + at, 51 + at]);
    }
    for (let at = 0; at < 12; at++) {
      for (const far of [0, 12]) {
        steps.push([58 + at, 72 + far, 59 + at, 72 + far]);
        steps.push([58 + far, 72 + at, 58 + far, 73 + at]);
      }
    }
    const matrix = new DOMMatrix([8, 4, -8, 4, 250, -350]);
    const draw = (blocks: unknown) => {
      const canvas = document.createElement("canvas");
      canvas.width = canvas.height = 400;
      const context = canvas.getContext("2d");
      if (!context) throw new Error("Missing test context");
      paintBorders(context, matrix, blocks, 1);
      return context.getImageData(0, 0, 400, 400).data;
    };
    const joined = draw(borderBlocks(steps));
    const single = draw(
      steps.map((step) => {
        const [x0 = 0, y0 = 0, x1 = 0, y1 = 0] = step;
        const path = new Path2D();
        path.moveTo(x0, y0);
        path.lineTo(x1, y1);
        return { path, box: step };
      }),
    );
    let most = 0,
      drawn = 0;
    for (let at = 3; at < joined.length; at += 4) {
      most = Math.max(
        most,
        Math.abs((joined[at] ?? 0) - (single[at] ?? 0)),
      );
      if (joined[at]) drawn++;
    }
    return { most, drawn };
  });
  expect(result.drawn).toBeGreaterThan(1000);
  // Smoothed edges may round differently; nothing is missing or added.
  expect(result.most).toBeLessThan(40);
});
