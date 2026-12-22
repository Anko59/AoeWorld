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
