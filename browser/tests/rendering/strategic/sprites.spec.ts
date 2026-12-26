import { expect } from "@playwright/test";
import { PNG } from "pngjs";
import { test } from "../../../server.js";

test("building pictures nobody asks for any more give their memory back at once", async ({
  page,
}) => {
  const page32 = new PNG({ width: 32, height: 32 });
  page32.data.fill(255);
  const body = PNG.sync.write(page32);
  await page.route("**/sprites-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.route("**/asset-pack/*.png", (route) =>
    route.fulfill({ contentType: "image/png", body }),
  );
  await page.goto("/sprites-test");
  const seen = await page.evaluate(async () => {
    const made: HTMLCanvasElement[] = [];
    const create = document.createElement.bind(document);
    document.createElement = ((tag: string) => {
      const node = create(tag);
      if (node instanceof HTMLCanvasElement) made.push(node);
      return node;
    }) as typeof document.createElement;
    let now = 0;
    performance.now = () => now;
    const module = "/navigation/landscape/sprites.js";
    const { buildingSprite, installSprites } = await import(module);
    const frame = {
      ...{ x: 0, y: 0, width: 32, height: 32, anchor_x: 16, anchor_y: 16 },
      images: ["colour.png", "mask.png"],
    };
    installSprites(new Map([[1, [{ dx: 0, dy: 0, frame }]]]));
    const baked = async (first: number, count: number) => {
      for (let colour = first; colour < first + count; colour++) {
        for (let tries = 0; !buildingSprite(1, colour); tries++) {
          if (tries > 500) throw new Error(`picture ${colour} never came`);
          await new Promise((resolve) => setTimeout(resolve, 5));
        }
      }
    };
    const held = () => made.filter((canvas) => canvas.width > 0).length;
    // All in view: every one is kept, also beyond the limit of 256.
    await baked(1, 260);
    const inView = held();
    // The view moved on ten seconds ago.
    now = 10_000;
    await baked(1001, 1);
    const { canvas } = buildingSprite(1, 1001);
    const pixel = canvas.getContext("2d").getImageData(16, 16, 1, 1).data;
    return { inView, after: held(), alpha: pixel[3] };
  });
  // Nothing but the pictures themselves: no source or read-back canvas.
  expect(seen).toEqual({ inView: 260, after: 256, alpha: 255 });
});
