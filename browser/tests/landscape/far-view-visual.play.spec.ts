import { expect } from "@playwright/test";
import { PNG } from "pngjs";
import { test } from "../../server.js";

// Native ids resolve through DAT recipes; the fixture supplies two compositions.
const solid = (rgba: [number, number, number, number]) => {
  const png = new PNG({ width: 128, height: 128 });
  for (let i = 0; i < png.data.length; i += 4) png.data.set(rgba, i);
  return PNG.sync.write(png);
};

test("the far view paints terrain and real building sprites, not a black plane with chips", async ({
  page,
}) => {
  await page.route("**/asset-pack/buildings/color-000.png", (route) =>
    route.fulfill({
      contentType: "image/png",
      body: solid([200, 160, 90, 255]),
    }),
  );
  await page.route("**/asset-pack/buildings/player-000.png", (route) =>
    route.fulfill({ contentType: "image/png", body: solid([200, 0, 0, 255]) }),
  );
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas><section id="bottom-panel"><div id="commands"></div><div id="selection" data-count="0"></div></section>',
    }),
  );
  await page.goto("/landscape-test");
  const state = [8000, 8000, 500, 500, 1280, 720, 0.04, 1];
  await page.evaluate(async (frame) => {
    // @ts-expect-error Served browser module.
    const { paintTerrain } = await import("/navigation/landscape/terrain.js");
    // @ts-expect-error Served browser module.
    const { initStrategic } = await import("/navigation/strategic.js");
    document.documentElement.dataset.interfaceArt = "original";
    const s = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    s.installSprites(
      new Map(
        [109, 82].map((id) => [
          id,
          [
            {
              frame: {
                x: 0,
                y: 0,
                width: 96,
                height: 96,
                anchor_x: 48,
                anchor_y: 80,
                images: ["buildings/color-000.png", "buildings/player-000.png"],
              },
              dx: 0,
              dy: 0,
            },
          ],
        ]),
      ),
    );
    // Grass everywhere: a raster is available, so the plane must not be black.
    const raster = { samples: 64, cells: new Uint8Array(64 * 64).fill(0x80) };
    (window as unknown as { rasterPixel: number[] }).rasterPixel = Array.from(
      paintTerrain(raster).getContext("2d").getImageData(8, 8, 1, 1).data,
    ) as number[];
    s.terrain(raster);
    s.settlements([
      10, 498, 498, 502, 502, 0, 0x4191f5, 1, 109, 1, 11, 506, 500, 509, 503, 5,
      0x4191f5, 1, 50, 1, 12, 490, 500, 494, 504, 16, 0x4191f5, 0, 82, 2,
    ]);
    s.receive([], [], [498, 498, 540, 502, 23], [], [], []);
    (window as unknown as { farFrame: () => void }).farFrame = () =>
      s.frame(frame);
    s.frame(frame);
  }, state);
  const canvas = page.locator("#strategic-scene");
  // Sprites bake off the critical path, then the model redraws itself.
  await expect
    .poll(async () => Number(await canvas.getAttribute("data-sprites")), {
      timeout: 15_000,
    })
    .toBeGreaterThan(0);
  expect(Number(await canvas.getAttribute("data-settlements"))).toBeGreaterThan(
    0,
  );
  const readRoadPixels = () =>
    canvas.evaluate((node: HTMLCanvasElement) => {
      const context = node.getContext("2d");
      if (!context) throw new Error("Strategic context missing");
      return (
        [
          [640, 360],
          [717, 398],
        ] as const
      ).map(([x, y]) => Array.from(context.getImageData(x, y, 1, 1).data));
    });
  const [overlap, exposedRoad] = await readRoadPixels();
  expect(exposedRoad).toEqual([214, 181, 123, 255]);
  await page
    .locator('[data-layer="roads"]')
    .evaluate((button: HTMLButtonElement) => button.click());
  const [buildingOnly, groundOnly] = await readRoadPixels();
  expect(overlap).toEqual(buildingOnly);
  expect(exposedRoad).not.toEqual(groundOnly);
  const lit = await canvas.evaluate((node: HTMLCanvasElement) => {
    const data = node
      .getContext("2d")
      ?.getImageData(0, 0, node.width, node.height).data;
    if (!data) return 0;
    let bright = 0,
      total = 0;
    for (let i = 0; i < data.length; i += 4 * 97) {
      total++;
      if ((data[i] ?? 0) + (data[i + 1] ?? 0) + (data[i + 2] ?? 0) > 60)
        bright++;
    }
    return bright / total;
  });
  expect(lit).toBeGreaterThan(0.9);
  // A corner far from every place shows the raster's own colour, not the clear colour.
  const [corner, raster] = await Promise.all([
    canvas.evaluate((node: HTMLCanvasElement) =>
      Array.from(node.getContext("2d")?.getImageData(20, 20, 1, 1).data ?? []),
    ),
    page.evaluate(
      () => (window as unknown as { rasterPixel: number[] }).rasterPixel,
    ),
  ]);
  for (let i = 0; i < 3; i++)
    expect(Math.abs((corner[i] ?? 0) - (raster[i] ?? 0))).toBeLessThan(40);
  expect(
    raster.reduce((sum, v) => sum + v, 0) - (raster[3] ?? 0),
  ).toBeGreaterThan(60);
});

test("fish, forage and wood keep their own counts, and only of ground that is explored", async ({
  page,
}) => {
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<svg id="fog-test"><g id="minimap-terrain"></g></svg><canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/landscape-test");
  const result = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { initStrategic } = await import("/navigation/strategic.js");
    // @ts-expect-error Served browser module.
    const { initFogMap } = await import("/navigation/fog.js");
    const fog = initFogMap(document.getElementById("fog-test"));
    const at = (x: number, y: number, seen: number) =>
      y * 256 + x + seen * 65536;
    fog(false, [
      ...[at(102, 102, 1), at(106, 102, 2)],
      ...[at(119, 130, 2), at(123, 133, 2), at(121, 130, 1)],
    ]);
    const strategic = initStrategic(fog, {
      records: () => [],
      revision: () => 0,
    });
    const cells = new Uint8Array(64 * 64).fill(0x80);
    cells[25 * 64 + 25] = cells[25 * 64 + 26] = cells[40 * 64 + 40] = 0x82;
    strategic.terrain({ samples: 64, cells });
    strategic.resources([
      4, 119, 130, 20, 0, 5, 123, 133, 22, 0, 5, 247, 37, 24, 0, 0, 121, 130,
      26, 0, 1, 102, 102, 28, 0, 1, 106, 102, 30, 0, 1, 162, 162, 32, 0,
    ]);
    const state = [256, 256, 128, 128, 1280, 720, 0.04, 1];
    const canvas =
      document.querySelector<HTMLCanvasElement>("#strategic-scene");
    if (!canvas) throw Error("Strategic canvas missing");
    // What the symbols of food, wood and fish stand for together.
    const counts = () => {
      const symbols: { layer: string; lane: number; count: number }[] =
        JSON.parse(canvas.dataset.symbols ?? "[]");
      return [0, 1, 4].map((kind) =>
        symbols
          .filter((s) => s.layer === "resources" && s.lane === kind)
          .reduce((sum, s) => sum + s.count, 0),
      );
    };
    // The counts follow the ground once a second.
    const later = async () => {
      await new Promise((resolve) => setTimeout(resolve, 1100));
      strategic.frame(state);
      return counts();
    };
    strategic.frame(state);
    const initial = counts();
    strategic.depleted([20, 0, 22, 0], true, true);
    const depleted = await later();
    fog(true, []);
    const revealed = await later();
    const button = document.querySelector<HTMLButtonElement>(
      '[data-layer="resources"]',
    );
    if (!button) throw Error("Resource layer button missing");
    button.click();
    return [initial, depleted, revealed, counts()];
  });
  expect(result).toEqual([
    [1, 2, 2],
    [1, 2, 0],
    [1, 3, 1],
    [0, 0, 0],
  ]);
});

test("strategic portraits use the prepared crop on their first draw", async ({
  page,
}) => {
  await page.route("**/portrait-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<section id="bottom-panel"></section>',
    }),
  );
  const art = {
    page: "colour.png",
    x: 16,
    y: 8,
    width: 32,
    height: 32,
    page_width: 128,
    page_height: 128,
  };
  await page.route("**/asset-pack/**/interface.json", (route) =>
    route.fulfill({ json: {} }),
  );
  await page.route("**/asset-pack/interface.json", (route) =>
    route.fulfill({ json: { units: { 109: art, 83: art } } }),
  );
  const sheet = new PNG({ width: 128, height: 128 });
  for (let y = 8; y < 40; y++)
    for (let x = 16; x < 48; x++)
      sheet.data.set([55, 121, 82, 255], (128 * y + x) * 4);
  await page.route("**/asset-pack/colour.png", (route) =>
    route.fulfill({ contentType: "image/png", body: PNG.sync.write(sheet) }),
  );
  await page.goto("/portrait-test");
  const result = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const ui = await import("/interface/ui-art.js");
    ui.initArt();
    await ui.artReady;
    const prototype = CanvasRenderingContext2D.prototype;
    const draw = prototype.drawImage;
    let atlasDraws = 0;
    prototype.drawImage = new Proxy(draw, {
      apply(target, context, args) {
        if (args[0] instanceof HTMLImageElement) atlasDraws++;
        return Reflect.apply(target, context, args);
      },
    });
    try {
      const portraits = [
        ["TownCenter", 96],
        ["Villager", 64],
      ] as const;
      const crops = portraits.map(([kind, size]) => {
        const canvas: HTMLCanvasElement | null = ui.kindSprite(kind, size);
        const context = canvas?.getContext("2d");
        if (!canvas || !context)
          throw new Error(`Missing portrait canvas for ${kind}`);
        return [
          canvas.width,
          canvas.height,
          ...context.getImageData(4, 4, 1, 1).data,
        ];
      });
      return { crops, atlasDraws };
    } finally {
      prototype.drawImage = draw;
    }
  });
  expect(result.crops).toEqual([
    [96, 96, 55, 121, 82, 255],
    [64, 64, 55, 121, 82, 255],
  ]);
  expect(result.atlasDraws).toBe(0);
});

test("panning moves the painted roads instead of filling them again and keeps bridge strokes in screen pixels", async ({
  page,
}) => {
  await page.route("**/roads-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/roads-test");
  const frames = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { initTokens } = await import("/navigation/tokens.js");
    const tokens = initTokens();
    const canvas = document.createElement("canvas");
    canvas.width = 400;
    canvas.height = 150;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Missing test context");
    const roads = [];
    for (let x = 0; x < 128; x++) roads.push(x, 0, x + 1, 10, 23);
    const input = new Float64Array([...roads, 0, 30, 128, 30, 7]);
    tokens.update([], [], input);
    let fills = 0;
    // Counts the fills of the screen and of any picture kept beside it.
    const fill = CanvasRenderingContext2D.prototype.fill as (
      ...args: unknown[]
    ) => void;
    CanvasRenderingContext2D.prototype.fill = function (...args: unknown[]) {
      fills++;
      fill.apply(this, args);
    };
    function sample(ctx: CanvasRenderingContext2D, offset: number) {
      ctx.clearRect(0, 0, 400, 150);
      fills = 0;
      tokens.drawRoads(
        ctx,
        ([x, y]: [number, number]) => [2 * x + offset, 3 * y + 10],
        () => ctx.setTransform(2, 0, 0, 3, offset, 10),
      );
      const pixel = (x: number, y: number) =>
        ctx.getImageData(x + offset, y, 1, 1).data[3];
      return [
        pixel(3, 17),
        pixel(253, 17),
        pixel(6, 100),
        pixel(6, 104),
        ctx.getTransform().isIdentity,
        fills,
      ];
    }
    const a = sample(context, 0);
    const army = [7, 500, 500, 1, 0, 42, 1, 0, NaN, NaN, 20, 10, 10, 1, 1];
    tokens.update(army, [], input);
    const b = sample(context, 80);
    const c = sample(context, 40);
    // Farther than the picture reaches only what comes in is painted: no road
    // at first, none where the road is out of reach, and the road on the way
    // back, once.
    const far = [-200, -600, -200, -200].map((x) => sample(context, x)[5]);
    far.push(context.getImageData(40, 17, 1, 1).data[3]);
    // WASM can reuse the same view. Remove two road tiles and move the
    // bridge without changing the array length or the army.
    input[2] = 0;
    input[7] = 1;
    input[input.length - 4] = 40;
    input[input.length - 2] = 40;
    tokens.update(army, [], input);
    const changed = sample(context, 80);
    input.fill(0);
    const borrowed = sample(context, 80);
    tokens.update([], [], []);
    return [a, b, c, far, changed, borrowed, sample(context, 80)];
  });
  expect(frames).toEqual([
    // The first frame at a zoom, then the picture for that zoom.
    [255, 255, 255, 0, true, 1],
    [255, 255, 255, 0, true, 1],
    [255, 255, 255, 0, true, 0],
    [0, 0, 1, 0, 255],
    [0, 255, 0, 0, true, 1],
    [0, 255, 0, 0, true, 0],
    [0, 0, 0, 0, true, 0],
  ]);
});

test("map zoom glows inward from a holding's edge; continent zoom keeps a translucent realm wash over terrain", async ({
  page,
}) => {
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas><section id="bottom-panel"><div id="commands"></div><div id="selection" data-count="0"></div></section>',
    }),
  );
  await page.goto("/landscape-test");
  const read = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { initStrategic } = await import("/navigation/strategic.js");
    const s = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    s.terrain({ samples: 64, cells: new Uint8Array(64 * 64).fill(0x80) });
    // One red realm: 40 x 40 tiles at the camera, then 400 x 400 for the continent view.
    s.holdings(
      Array.from({ length: 40 }, (_, i) => [
        2480,
        2480 + i,
        2520,
        0xf54141,
      ]).flat(),
    );
    const canvas =
      document.querySelector<HTMLCanvasElement>("#strategic-scene");
    const at = (x: number, y: number) =>
      Array.from(canvas?.getContext("2d")?.getImageData(x, y, 1, 1).data ?? []);
    s.frame([5000, 5000, 2500, 2500, 1280, 720, 0.04, 2]);
    const glow = [at(548, 360), at(640, 360), at(300, 360)];
    s.holdings(
      Array.from({ length: 400 }, (_, i) => [
        2300,
        2300 + i,
        2700,
        0xf54141,
      ]).flat(),
    );
    s.frame([5000, 5000, 2500, 2500, 1280, 720, 0.002, 2]);
    return { glow, wash: [at(640, 360), at(400, 360)] };
  });
  const [edge, deep, outside] = read.glow as number[][];
  // The red channel rises towards the border and above the plain ground outside.
  expect((edge?.[0] ?? 0) - (deep?.[0] ?? 0)).toBeGreaterThan(15);
  expect((deep?.[0] ?? 0) - (outside?.[0] ?? 0)).toBeGreaterThan(0);
  const [realm, ground] = read.wash as number[][];
  expect((realm?.[0] ?? 0) - (realm?.[1] ?? 0)).toBeGreaterThan(40);
  expect(ground).toEqual(outside);
});

test("a fight is one marker with both sides' men whenever two realms meet, however few", async ({
  page,
}) => {
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas><section id="bottom-panel"><div id="commands"></div><div id="selection" data-count="0"></div></section>',
    }),
  );
  await page.goto("/landscape-test");
  const read = await page.evaluate(async () => {
    const { fightBadge, findFights } = await import(
      "/navigation/landscape/fights.js" as string
    );
    // @ts-expect-error Served browser module.
    const { countUnits } = await import("/navigation/landscape/groups.js");
    const squad = (owner: number, x: number, men: number, mine = 0) =>
      Array.from({ length: men }, () => [
        16 | mine | (owner === 1 ? 0 : 2 ** 20),
        x,
        2500,
        owner,
        0xf54141,
      ]).flat();
    const summary = (records: number[]) =>
      findFights(countUnits(records)).map((fight: object) => {
        const { text, yours } = fightBadge(fight);
        return [text, yours];
      });
    return {
      two: summary([...squad(1, 2500, 30, 8), ...squad(2, 2510, 20)]),
      three: summary([
        ...squad(1, 2500, 12),
        ...squad(2, 2510, 20),
        ...squad(3, 2505, 8),
      ]),
      few: summary([...squad(1, 2500, 8), ...squad(2, 2510, 6)]),
      lone: summary([...squad(1, 2500, 1, 8), ...squad(2, 2510, 1)]),
      same: summary([...squad(1, 2500, 30), ...squad(1, 2510, 30)]),
      far: summary([...squad(1, 2500, 30), ...squad(2, 2900, 30)]),
    };
  });
  expect(read.two).toEqual([["30 vs 20", true]]);
  expect(read.three).toEqual([["20 vs 12 +1", false]]);
  expect(read.few).toEqual([["8 vs 6", false]]);
  expect(read.lone).toEqual([["1 vs 1", true]]);
  expect(read.same).toEqual([]);
  expect(read.far).toEqual([]);
});
