import { expect } from "@playwright/test";
import { test } from "../../server.js";

test.beforeEach(async ({ page }) => {
  await page.route("**/memory-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<!doctype html><body>" }),
  );
  await page.goto("/memory-test");
});

test("charted resources follow the fog, cuts and returns exactly", async ({
  page,
}) => {
  // Two stands of trees, a mine beside the second one, and fish.
  const word = (kind: number, count: number, x: number) =>
    (kind | (count << 3) | (x << 10)) >>> 0;
  const chart = new Uint32Array(
    [
      [word(1, 5, 4), 4],
      [word(1, 7, 84), 4],
      [word(2, 1, 81), 2],
      [word(4, 1, 90), 60],
    ].flat(),
  );
  await page.route("**/maps/small/resources", (route) =>
    route.fulfill({
      contentType: "application/octet-stream",
      body: Buffer.from(chart.buffer),
    }),
  );
  const seen = await page.evaluate(async () => {
    const module = "/navigation/landscape/resources.js";
    const { initResources } = await import(module);
    let east = 0.5;
    const fog = {
      disabled: false,
      revision: 1,
      explored: (x: number) => x < east,
    };
    const resources = initResources(fog);
    resources.world(100, 100);
    resources.map("small");
    let now = 0;
    const counts = async () => {
      for (let n = 0; n < 5; n++) {
        resources.refresh((now += 2000));
        await new Promise(requestAnimationFrame);
      }
      return (
        resources.items(20) as { side: number; count: number; x: number }[]
      )
        .map((cell) => [cell.side, cell.count, cell.x].join())
        .sort();
    };
    resources.refresh(0);
    while (resources.size !== 14) await new Promise(requestAnimationFrame);
    const views = [await counts()];
    const hidden = resources.hiddenBytes;
    // A tree of each stand falls, one of them still unexplored.
    const trees = [2 << 1, 86 << 1].flatMap((id) => [id, 0]);
    resources.remove(trees, false, false);
    views.push(await counts());
    east = 1;
    fog.revision++;
    views.push(await counts());
    // A new whole list without them: both stand again.
    resources.remove([], true, true);
    views.push(await counts());
    fog.disabled = true;
    fog.revision++;
    views.push(await counts());
    const visible = resources.hiddenBytes;
    fog.disabled = false;
    east = 0.5;
    fog.revision++;
    views.push(await counts());
    return { views, hidden, visible, again: resources.hiddenBytes };
  });
  const all = ["1,5,4.5", "1,7,84.5", "2,1,81.5", "4,1,90.5"];
  expect(seen.hidden).toBeGreaterThan(0);
  expect(seen.visible).toBe(0);
  expect(seen.again).toEqual(seen.hidden);
  expect(seen.views).toEqual([
    ["1,5,4.5"],
    ["1,4,4.5"],
    ["1,4,4.5", "1,6,84.5", "2,1,81.5", "4,1,90.5"],
    all,
    all,
    ["1,5,4.5"],
  ]);
});

test("the town view keeps walls and counts, and releases individual plots", async ({
  page,
}) => {
  const views = await page.evaluate(async () => {
    const module = "/navigation/landscape/settlements.js";
    const { initSettlements } = await import(module);
    const places = initSettlements(() => null);
    const row = (id: number, x: number, kind: number) => [
      id,
      x,
      20,
      x + 1,
      21,
      kind,
      0xff0000,
      0,
      -1,
      2,
    ];
    places.update([...row(1, 10, 1), ...row(2, 20, 5), ...row(3, 30, 7)]);
    const context = document.createElement("canvas").getContext("2d");
    const space = { owner: () => undefined, take: () => undefined };
    const rect = Path2D.prototype.rect;
    const made: number[] = [];
    Path2D.prototype.rect = function (x, y, w, h) {
      made.push(x);
      rect.call(this, x, y, w, h);
    };
    const draw = (town: boolean, offset = 0) => {
      const { fields, borders, icons } = places.draw(
        context,
        ([x, y]: [number, number]) => [x + 100 + offset, y + 100],
        true,
        300,
        150,
        1,
        () => undefined,
        0.06,
        space,
        town,
      );
      return [fields, borders, icons, ...made.splice(0).sort()];
    };
    const read = [
      draw(true),
      draw(false),
      draw(false),
      draw(true),
      draw(false),
      draw(false, 600),
      draw(false),
    ];
    places.show(false);
    draw(false);
    places.release();
    const last = draw(false);
    places.update(
      Array.from({ length: 100 }, (_, i) => row(i, 10 + i * 512, 1)).flat(),
    );
    let peak = 0;
    for (let i = 0; i < 100; i++) {
      draw(false, -i * 512);
      peak = Math.max(peak, places.retained());
    }
    draw(true);
    return [...read, last, [peak, places.retained()]];
  });
  expect(views).toEqual([
    [1, 1, 0, 30],
    [1, 1, 1, 10],
    [1, 1, 1],
    [1, 1, 0],
    [1, 1, 1, 10],
    [0, 0, 0],
    [1, 1, 1, 10, 30],
    [1, 1, 1, 10, 30],
    [1, 0],
  ]);
});

test("returning to a small settlement list releases the large backing store", async ({
  page,
}) => {
  const read = await page.evaluate(async () => {
    const module = "/navigation/landscape/settlements.js";
    const { initSettlements } = await import(module);
    const places = initSettlements(() => null);
    const rows = new Float64Array(1024 * 10);
    for (let id = 0; id < 1024; id++) {
      rows.set([id, id, 0, id + 1, 1, 1, 0xff0000, 0, -1, 2], id * 10);
    }
    places.update(rows);
    const original = places.rows().buffer;
    rows[1] = -1;
    places.update(rows);
    const reused = original === places.rows().buffer;
    rows.fill(0);
    places.patch(
      [],
      Array.from({ length: 1023 }, (_, i) => i),
    );
    const kept = places.rows();
    const bytes = kept.buffer.byteLength;
    const id = kept[0];
    places.patch([], [1023]);
    return { bytes, id, reused, empty: places.rows().buffer.byteLength };
  });
  expect(read.reused).toBe(true);
  expect(read.id).toBe(1023);
  expect(read.bytes).toBeLessThan(1024);
  expect(read.empty).toBe(0);
});

test("downloads left behind on a fast pan do not accumulate without a paint", async ({
  page,
}) => {
  const kept = await page.evaluate(async () => {
    const land = "/navigation/landscape/ground/index.js";
    const { initGround } = await import(land);
    const paint = "/navigation/landscape/ground/paint.js";
    const { bytesOf } = await import(paint);
    const ground = initGround();
    ground.reset("pan");
    ground.raster({ samples: 4, cells: new Uint8Array(16).fill(0x80) });
    let requests = 0;
    window.fetch = async (url) => {
      requests++;
      const level = Number(String(url).split("/").at(-3));
      const data = new ArrayBuffer(bytesOf(level));
      return { ok: true, arrayBuffer: async () => data } as Response;
    };
    // Finish every download after its frame. Jump far enough that even
    // the coarse squares never get a second frame in which to paint.
    const move = async (n: number) => {
      const x = 512 + (n % 16) * 1024;
      const y = 512 + Math.floor(n / 16) * 1024;
      ground.prepare([16384, 16384, x, y, 320, 180, 0.12], n);
      await Promise.resolve();
      await Promise.resolve();
      return ground.memory();
    };
    const first = await move(0);
    for (let n = 1; n < 128; n++) await move(n);
    const last = await move(128);
    await move(128);
    const painted = ground.changes().length;
    ground.release();
    return { first, last, requests, painted, closed: ground.memory() };
  });
  expect(kept.first.bytes).toBeGreaterThan(0);
  expect(kept.requests).toBeGreaterThan(128);
  expect(kept.last).toEqual(kept.first);
  expect(kept.painted).toBeGreaterThan(0);
  expect(kept.closed).toEqual({ bytes: 0, squares: 0, loading: 0 });
});

test("a tree overlay gives back blocks after the last tree leaves", async ({
  page,
}) => {
  const kept = await page.evaluate(async () => {
    const path = "/navigation/landscape/ground/tiles.js";
    const { createTiles } = await import(path);
    const tiles = createTiles();
    tiles.change([1, 1, 2, 1], []);
    tiles.change([], [1, 1]);
    for (let i = 1; i <= 1000; i++) {
      const pair = [(i % 40) * 128, Math.ceil(i / 40) * 128];
      tiles.change(pair, []);
      tiles.change([], pair);
    }
    const one = tiles.bytes;
    const boxes = tiles.change([], [2, 1]);
    return { one, boxes: boxes.length, empty: tiles.bytes };
  });
  expect(kept).toEqual({ one: 2048, boxes: 1, empty: 0 });
});

test("far roads join across blocks and a new bend removes the shortcut", async ({
  page,
}) => {
  const painted = await page.evaluate(async () => {
    const module = "/navigation/roads.js";
    const { createRoads } = await import(module);
    const roads = createRoads();
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 80;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Road test needs a 2D context");
    // Centre a block corner on pixel 40,40 at twenty pixels per tile.
    const matrix = new DOMMatrix([20, 0, 0, 20, -5080, -5080]);
    const probe = (tiles: [number, number][], bridges: number[][] = []) => {
      roads.set([tiles.flatMap(([x, y]) => [x, y, x + 1, y + 1]), []], bridges);
      context.clearRect(0, 0, 80, 80);
      roads.draw(context, matrix);
      const ink = (x: number, y: number) =>
        (context.getImageData(x, y, 1, 1).data[3] ?? 0) > 128;
      return [ink(30, 30), ink(42, 38), ink(29, 39), ink(50, 30)];
    };
    const pair: [number, number][] = [
      [255, 255],
      [256, 256],
    ];
    const result = [
      probe(pair),
      probe(pair),
      probe([...pair, [256, 255]]),
      probe(pair),
      probe(pair.slice(0, 1)),
      probe(pair.slice(0, 1), [[256.5, 256.5, 259.5, 256.5]]),
      probe(pair.slice(0, 1)),
    ];
    // Check the last internal block boundary on a 262144-square map.
    const edge = 262144 - 256;
    matrix.e = matrix.f = 40 - 20 * edge;
    result.push(
      probe([
        [edge - 1, edge - 1],
        [edge, edge],
      ]),
    );
    roads.release();
    return result;
  });
  const joined = [true, true, false, false];
  expect(painted).toEqual([
    joined,
    joined,
    [true, false, false, true],
    joined,
    [true, false, false, false],
    joined,
    [true, false, false, false],
    joined,
  ]);
});

test("the far ground shows a farm as a field of the close view's colour", async ({
  page,
}) => {
  const seen = await page.evaluate(async () => {
    const paint = "/navigation/landscape/ground/paint.js";
    const tiles = "/navigation/landscape/ground/tiles.js";
    const { SIDE, STRIDE, bytesOf, openLand, squarePixels } = await import(
      paint
    );
    const { farmTiles } = await import(tiles);
    // Raster soil under everything; a level 3 square tells no ground sheets.
    // The close view's sheets give the colours: here soil and the field.
    Object.assign(globalThis, {
      aoeGroundColours: { 2: [90, 60, 30], 17: [10, 110, 20] },
    });
    const land = openLand({ samples: 4, cells: new Uint8Array(16).fill(0x83) });
    const square = {
      level: 3,
      tiles: false,
      x: 0,
      y: 0,
      sides: [1024, 1024],
      data: new Uint8Array(bytesOf(3)),
    };
    const none = () => new Uint16Array(STRIDE * STRIDE);
    const sown = none();
    sown[STRIDE + 1] = 64;
    const pixels = squarePixels(square, land, {
      felled: none(),
      planted: none(),
      sown,
    });
    const at = (x: number) => [
      ...pixels.slice((STRIDE + x) * 4, (STRIDE + x) * 4 + 3),
    ];
    const row = [1, 0, 8, 8, 16, 5, 0xffffff, 0];
    return {
      side: SIDE,
      field: at(1),
      soil: at(2),
      farm: farmTiles(row, 0).length / 2,
      house: farmTiles([...row.slice(0, 5), 1, ...row.slice(6)], 0).length,
    };
  });
  expect(seen.field).toEqual([10, 110, 20]);
  expect(seen.soil).toEqual([90, 60, 30]);
  expect(seen.farm).toBe(64);
  expect(seen.house).toBe(0);
});

test("late cuts coalesce behind a snapshot without losing the next cut", async ({
  page,
}) => {
  const kept = await page.evaluate(async () => {
    const path = "/navigation/landscape/resources.js";
    const { initResources } = await import(path);
    const frames: FrameRequestCallback[] = [];
    window.requestAnimationFrame = (run) => frames.push(run);
    const resources = initResources({ disabled: true, revision: 0 });
    resources.world(16384, 16384);
    resources.add([1, 0.5, 0.5, 0, 0, 1, 1.5, 0.5, 2, 0]);
    const old = new Uint32Array(12000);
    for (let at = 0; at < old.length; at += 2) old[at] = at + 4;
    resources.remove(old, true, true);
    for (let n = 0; n < 1000; n++) resources.remove([0, 0], false, false, true);
    resources.remove([2, 0], false, false, true);
    const waiting = resources.pendingJobs;
    for (let n = 0; n < 200; n++) resources.remove(old, true, false);
    const partial = resources.pendingJobs;
    resources.remove([2, 0], false, false, true);
    for (let n = 0; n < 32; n++) frames.shift()?.(0);
    const cut = resources.size;
    resources.remove([2, 0], true, true);
    for (let n = 0; n < 32; n++) frames.shift()?.(0);
    return {
      waiting,
      partial,
      cut,
      live: resources.size,
      frames: frames.length,
    };
  });
  expect(kept).toEqual({ waiting: 2, partial: 3, cut: 0, live: 1, frames: 0 });
});

test("abandoned resource pages leave no spent tiles in the live map", async ({
  page,
}) => {
  const kept = await page.evaluate(async () => {
    const path = "/navigation/landscape/resources.js";
    const { initResources } = await import(path);
    const resources = initResources({ disabled: true, revision: 0 });
    resources.world(1024, 1024);
    resources.add([1, 0.5, 0.5, 0, 0, 1, 1.5, 0.5, 2, 0]);
    for (let x = 0; x < 100; x++) resources.remove([x << 1, 0], true, false);
    resources.remove([2, 0], false, false, true);
    const visible = resources.items(20).length;
    const live = resources.size;
    resources.remove([0, 0], true, false);
    resources.remove([2, 0], false, true);
    return { visible, live, after: resources.size };
  });
  expect(kept).toEqual({ visible: 1, live: 1, after: 0 });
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
      const scale = tiles ? TEXELS : 1;
      const at = (x: number) =>
        ((15 * scale + scale - 1) * STRIDE * scale + x * scale + scale - 1) * 4;
      return [
        pixels[at(10)] > pixels[at(12)],
        pixels[at(16)] === blank[at(16)],
        tiles || pixels[at(29)] > blank[at(29)],
        pixels[at(40)] === river[at(40)],
      ];
    });
  });
  for (const row of rows) expect(row).toEqual([true, true, true, true]);
});
