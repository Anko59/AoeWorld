import { deflateSync } from "node:zlib";
import { expect } from "@playwright/test";
import { PNG } from "pngjs";
import { test } from "../../server.js";

test("far thumbnails distinguish observed Dark and Imperial building recipes", async ({
  page,
}) => {
  const png = new PNG({ width: 4, height: 2 });
  for (let y = 0; y < 2; y++)
    for (let x = 0; x < 4; x++)
      png.data.set(
        x < 2 ? [220, 50, 20, 255] : [20, 80, 220, 255],
        (y * 4 + x) * 4,
      );
  await page.route("**/asset-pack/buildings/color.png", (route) =>
    route.fulfill({ contentType: "image/png", body: PNG.sync.write(png) }),
  );
  await page.route("**/asset-pack/buildings/player.png", (route) =>
    route.fulfill({
      contentType: "image/png",
      body: PNG.sync.write(new PNG({ width: 4, height: 2 })),
    }),
  );
  await page.route("**/age-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/age-test");
  const colours = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const sprites = await import("/navigation/landscape/sprites.js");
    sprites.installSprites(
      new Map(
        [109, 142].map((id, i) => [
          id,
          [
            {
              frame: {
                x: 2 * i,
                y: 0,
                width: 2,
                height: 2,
                anchor_x: 1,
                anchor_y: 2,
                images: ["buildings/color.png", "buildings/player.png"],
              },
              dx: 0,
              dy: 0,
            },
          ],
        ]),
      ),
    );
    const sample = async (id: number) => {
      let image = sprites.buildingSprite(id, 0x4191f5);
      if (!image) {
        await new Promise<void>((resolve) => sprites.onSprites(resolve));
        image = sprites.buildingSprite(id, 0x4191f5);
      }
      if (!image) throw new Error(`No far art for native building ${id}`);
      return Array.from(
        image.canvas.getContext("2d").getImageData(0, 0, 1, 1).data,
      );
    };
    return [await sample(109), await sample(142)];
  });
  expect(colours).toEqual([
    [220, 50, 20, 255],
    [20, 80, 220, 255],
  ]);
});

test("far thumbnails decode streamed civilisation architecture", async ({
  page,
}) => {
  const palettes = [
    [61, 110, 63, 255],
    [197, 81, 46, 255],
  ];
  const frames = palettes.map((rgba) => {
    // Width and height followed by the colour, player-mask and shadow planes.
    const colour = Buffer.from(rgba);
    return deflateSync(
      Buffer.concat([Buffer.from([1, 0, 1, 0]), colour, Buffer.alloc(8)]),
    );
  });
  const chunk = Buffer.concat(frames);
  await page.route("**/asset-pack/civilisations/frames-0000.bin", (route) =>
    route.fulfill({ contentType: "application/octet-stream", body: chunk }),
  );
  await page.route("**/architecture-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/architecture-test");
  const colours = await page.evaluate(
    async (lengths) => {
      // @ts-expect-error Served browser module.
      const wasm = await import("/pkg/aoe_client.js");
      await wasm.default();
      // @ts-expect-error Served browser module.
      const sprites = await import("/navigation/landscape/sprites.js");
      const keys = [65546, 65556];
      sprites.installSprites(
        new Map(
          keys.map((key, i) => [
            key,
            [
              {
                frame: {
                  width: 1,
                  height: 1,
                  anchor_x: 0,
                  anchor_y: 1,
                  bytes: [
                    "civilisations/frames-0000.bin",
                    i === 0 ? 0 : lengths[0],
                    lengths[i],
                  ],
                },
                dx: 0,
                dy: 0,
                scale: 1,
              },
            ],
          ]),
        ),
      );
      const pixels = [];
      for (const key of keys) {
        let sprite = sprites.buildingSprite(key, 0x4191f5);
        if (!sprite) {
          await new Promise<void>((resolve) => sprites.onSprites(resolve));
          sprite = sprites.buildingSprite(key, 0x4191f5);
        }
        if (!sprite) throw new Error(`Missing civilisation thumbnail ${key}`);
        pixels.push(
          Array.from(
            sprite.canvas.getContext("2d").getImageData(0, 0, 1, 1).data,
          ),
        );
      }
      return pixels;
    },
    frames.map((frame) => frame.length),
  );
  expect(colours).toEqual(palettes);
});

test("every building picture in view stays loaded, and many arrive in a few redraws", async ({
  page,
}) => {
  const png = PNG.sync.write(new PNG({ width: 1, height: 1 }));
  await page.route("**/asset-pack/buildings/*.png", (route) =>
    route.fulfill({ contentType: "image/png", body: png }),
  );
  await page.route("**/realms-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/realms-test");
  const seen = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const sprites = await import("/navigation/landscape/sprites.js");
    const images = ["buildings/color.png", "buildings/player.png"];
    const frame = { x: 0, y: 0, width: 1, height: 1, anchor_x: 0, anchor_y: 1 };
    sprites.installSprites(
      new Map([[109, [{ frame: { ...frame, images }, dx: 0, dy: 0 }]]]),
    );
    const REALMS = 300;
    // One view that shows a Town Center of every realm.
    const missing = () => {
      let count = 0;
      for (let realm = 0; realm < REALMS; realm++)
        if (!sprites.buildingSprite(109, realm)) count++;
      return count;
    };
    let redraws = 0;
    let left = missing();
    sprites.onSprites(() => {
      redraws++;
      left = missing();
    });
    const end = performance.now() + 20_000;
    while (left && performance.now() < end)
      await new Promise((resolve) => setTimeout(resolve, 20));
    return { left, redraws };
  });
  expect(seen.left).toBe(0);
  expect(seen.redraws).toBeLessThan(100);
});
