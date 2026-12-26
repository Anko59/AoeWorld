import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("a layer that is switched off gives its pictures back, and shows the same when it is on again", async ({
  page,
}) => {
  await page.route("**/letting-go-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/letting-go-test");
  const seen = await page.evaluate(async () => {
    const made: HTMLCanvasElement[] = [];
    const create = document.createElement.bind(document);
    document.createElement = ((tag: string) => {
      const node = create(tag);
      if (node instanceof HTMLCanvasElement) made.push(node);
      return node;
    }) as typeof document.createElement;
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initStrategic } = await import("/navigation/strategic.js");
    const strategic = initStrategic(
      { disabled: true, canvas: create("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    // The camera moves a little and back: each place is a redraw, and what is
    // kept is painted from the second redraw of a zoom on.
    const frames = async () => {
      for (const x of [501, 502, 501, 500]) {
        strategic.frame([1024, 1024, x, 500, 1280, 720, 0.05, 1, 1]);
        await new Promise((resolve) => setTimeout(resolve, 50));
      }
    };
    const far = document.getElementById("strategic-scene") as HTMLCanvasElement;
    const megapixels = () =>
      made.reduce((sum, c) => sum + c.width * c.height, 0) / 1e6;
    const colour = (x: number, y: number) =>
      Array.from(far.getContext("2d")?.getImageData(x, y, 1, 1).data ?? []);
    const toggle = (layer: string) =>
      document
        .querySelector<HTMLButtonElement>(
          `#strategic-layers [data-layer="${layer}"]`,
        )
        ?.click();
    const read = async (layer: string) => {
      const sample = () => ({ size: megapixels(), at: colour(640, 360) });
      await frames();
      const on = sample();
      toggle(layer);
      await frames();
      const off = sample();
      toggle(layer);
      await frames();
      const again = sample();
      return {
        freed: on.size - off.size,
        hidden: String(on.at) !== String(off.at),
        same: String(on.at) === String(again.at),
      };
    };
    strategic.update([], [], [490, 490, 510, 510, 23], []);
    const roads = await read("roads");
    strategic.update([], [], [], []);
    const land: number[] = [];
    for (let y = 400; y < 600; y++) land.push(400, y, 600, 0x2_ff0000);
    strategic.holdings(land, 1);
    return { roads, ownership: await read("ownership") };
  });
  // The roads lie on one picture wider than the screen, the realms on squares.
  for (const layer of [seen.roads, seen.ownership]) {
    expect(layer.freed).toBeGreaterThan(1.5);
    expect(layer.hidden).toBe(true);
    expect(layer.same).toBe(true);
  }
});

test("a hidden page works off the changes of resources instead of keeping them", async ({
  page,
}) => {
  await page.route("**/letting-go-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<body></body>" }),
  );
  await page.goto("/letting-go-test");
  const sizes = await page.evaluate(async () => {
    // What a browser does to a page nobody sees.
    Object.defineProperty(document, "hidden", { value: true });
    window.requestAnimationFrame = () => 1;
    const module = "/navigation/landscape/resources.js";
    const { initResources } = await import(module);
    const resources = initResources({ disabled: true, revision: 0 });
    resources.world(1024, 1024);
    const nodes: number[] = [];
    // More than one step takes: kind, x, y and the id as two halves.
    for (let n = 0; n < 6000; n++) {
      const x = n % 1000;
      const y = Math.floor(n / 1000);
      nodes.push(1, x + 0.5, y + 0.5, (x << 1) | (y << 19), 0);
    }
    const sizes = [];
    resources.add(nodes);
    sizes.push(resources.size);
    resources.remove([0, 0], false, false);
    sizes.push(resources.size);
    return sizes;
  });
  expect(sizes[0]).toBeLessThan(6000);
  expect(sizes[1]).toBe(5999);
});

test("repeated HUD lists cost one pass while drawing falls behind", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const result = await page.evaluate(async () => {
    const module = "/navigation/landscape/resources.js";
    const { initResources } = await import(module);
    // Hold the frame clock, then allow one 1,024-node step per frame.
    const frames: FrameRequestCallback[] = [];
    window.requestAnimationFrame = (run) => frames.push(run);
    let time = 0;
    performance.now = () => (time += 10);
    const resources = initResources({ disabled: true, revision: 0 });
    resources.world(1024, 1024);
    const nodes = new Float64Array(12_000 * 5);
    for (let n = 0; n < nodes.length / 5; n++) {
      const x = n % 1000;
      const y = Math.floor(n / 1000);
      nodes.set([1, x + 0.5, y + 0.5, (x << 1) | (y << 19), 0], n * 5);
    }
    for (let n = 0; n < 20; n++) resources.add(nodes);
    // Deplete a tree still in the queue, then discover a placed mine on
    // that same tile. Neither may be lost when WASM reuses its memory.
    const mine = new Float64Array([2, 0.5, 10.5, 10 << 19, 32]);
    resources.remove([10 << 19, 0], false, false);
    resources.add(mine);
    nodes.fill(0);
    mine.fill(0);
    for (let n = 0; n < 10; n++) frames.shift()?.(time);
    const total = (kind: number) =>
      (resources.items(1) as { side: number; count: number }[]).reduce(
        (sum, cell) => sum + (cell.side === kind ? cell.count : 0),
        0,
      );
    return { waiting: frames.length, trees: total(1), gold: total(2) };
  });
  expect(result).toEqual({ waiting: 0, trees: 11_999, gold: 1 });
});

test("a complete fog snapshot releases older cuts without losing discoveries or later cuts", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const result = await page.evaluate(async () => {
    const module = "/navigation/landscape/resources.js";
    const { initResources } = await import(module);
    const frames: FrameRequestCallback[] = [];
    window.requestAnimationFrame = (run) => frames.push(run);
    let time = 0;
    performance.now = () => (time += 10);
    const resources = initResources({ disabled: true, revision: 0 });
    resources.world(16_384, 16_384);
    for (let x = 0; x < 4; x++) resources.add([x, x + 0.5, 0.5, x << 1, 0]);
    const old = new Uint32Array(12_000 * 2);
    for (let n = 0; n < old.length; n += 2) old[n] = n;
    resources.remove(old, true, true);
    const cut = resources.size;
    // Keep a discovery in the queue while fog switches outrun the frames.
    resources.add([2, 0.5, 0.5, 0, 32, 4, 4.5, 0.5, 8, 0]);
    for (let n = 0; n < 20; n++) resources.remove(old, true, true);
    const first = new Uint32Array([2, 0]);
    resources.remove(first, true, false);
    first.fill(0);
    resources.remove([6, 0], false, true);
    resources.remove([0, 32], false, false);
    for (let n = 0; n < 8; n++) frames.shift()?.(time);
    const living = (resources.items(1) as { side: number }[])
      .map((cell) => cell.side)
      .sort();
    return { cut, waiting: frames.length, size: resources.size, living };
  });
  expect(result).toEqual({ cut: 0, waiting: 0, size: 3, living: [0, 2, 4] });
});

test("the town view keeps walls and counts, and releases individual plots", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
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
    return [...read, draw(false)];
  });
  expect(views).toEqual([
    [1, 1, 0, 30],
    [1, 1, 1, 10, 20],
    [1, 1, 1],
    [1, 1, 0],
    [1, 1, 1, 10, 20],
    [0, 0, 0],
    [1, 1, 1, 10, 20, 30],
    [1, 1, 1, 10, 20, 30],
  ]);
});

test("returning to a small settlement list releases the large backing store", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async () => {
    const module = "/navigation/landscape/settlements.js";
    const { initSettlements } = await import(module);
    const places = initSettlements(() => null);
    const rows = new Float64Array(1024 * 10);
    for (let id = 0; id < 1024; id++) {
      rows.set([id, id, 0, id + 1, 1, 1, 0xff0000, 0, -1, 2], id * 10);
    }
    places.update(rows);
    rows.fill(0);
    places.patch(
      [],
      Array.from({ length: 1023 }, (_, i) => i),
    );
    const kept = places.rows();
    const bytes = kept.buffer.byteLength;
    const id = kept[0];
    places.patch([], [1023]);
    return { bytes, id, empty: places.rows().buffer.byteLength };
  });
  expect(read.id).toBe(1023);
  expect(read.bytes).toBeLessThan(1024);
  expect(read.empty).toBe(0);
});

test("the map asks for fresh sites after a reset or a new catalogue", async ({
  page,
}) => {
  await page.route("**/site-updates", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" width="1280" height="720"></canvas>',
    }),
  );
  await page.goto("/site-updates");
  const requests = await page.evaluate(async () => {
    const module = "/navigation/strategic.js";
    const catalog = "/interface/menu/catalog.js";
    const { initStrategic } = await import(module);
    const { installNative } = await import(catalog);
    const map = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    const seen = [map.needsSites()];
    map.settlements([], []);
    seen.push(map.needsSites());
    map.settlements(null, [], [1, 0, 0, 1, 1, 1, 100, 0, -1, 2], []);
    seen.push(map.needsSites());
    installNative([]);
    seen.push(map.needsSites());
    map.settlements(null, [], [], [1]);
    seen.push(map.needsSites());
    map.settlements([], []);
    seen.push(map.needsSites());
    map.reset();
    seen.push(map.needsSites());
    return seen;
  });
  expect(requests).toEqual([true, false, false, true, true, false, true]);
});

test("foreign forces open only around the camera and survive a return to the map", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const read = await page.evaluate(async () => {
    const module = "/navigation/landscape/groups.js";
    const { initUnits, BLOWS } = await import(module);
    let opened = 0;
    const units = initUnits(() => {
      opened++;
      return 0;
    });
    const reports = new Float64Array(4096 * 7);
    for (let i = 0; i < 4096; i++) {
      reports.set([i, 50, 3, 297, 4, 70, i % 2], i * 7);
    }
    units.forces(reports);
    reports.fill(0);
    // Half a tile beside the reports, so that the local cell opens alone.
    units.update([16 | BLOWS, 10.5, 50, 1, 50, 32, 10.5, 50, 1, 50], 1, 0);
    const unseen = opened;
    // Use the same scratch item for a local mixed fight, then foreign men.
    units.soldiers((x: number) => x === 10.5);
    const [far] = units.soldiers((x: number) => x === 4000);
    const sample = [
      opened,
      far.count,
      far.fighting,
      far.shares[0].kind,
      far.shares[0].kinds,
    ];
    const men = (cells: { count: number }[]) =>
      cells.reduce((n, cell) => n + cell.count, 0);
    const all = men(units.soldiers());
    units.release();
    units.update([], 2, 300);
    const workers = men(units.workers());
    units.forces([]);
    const before = men(units.soldiers());
    units.update([], 3, 600);
    const after = men(units.soldiers());
    return { unseen, sample, all, workers, before, after };
  });
  expect(read).toEqual({
    unseen: 0,
    sample: [2, 70, 0, 4, null],
    all: 2048 * 70 + 2,
    workers: 2048 * 70,
    before: 2048 * 70,
    after: 0,
  });
});
