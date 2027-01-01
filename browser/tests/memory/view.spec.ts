import { expect } from "@playwright/test";
import { PNG } from "pngjs";
import { test } from "../../server.js";

test.beforeEach(async ({ page }) => {
  await page.route("**/memory-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<!doctype html><body>" }),
  );
  await page.goto("/memory-test");
});

test("only forces near the view enter the groups, in the same update as the detailed men", async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const groups = "/navigation/landscape/groups.js";
    const layout = "/navigation/landscape/layout/group.js";
    const { initUnits, unitRule, BLOWS } = await import(groups);
    const { createLane, REACH } = await import(layout);
    let asked = 0,
      allied = false;
    const units = initUnits(() => {
      asked++;
      return Number(allied);
    });
    const lane = createLane(REACH.army, unitRule);
    const view = { cx: 12, cy: 12, unit: 10, width: 800, height: 600 };
    const soldiers = (cx = 12) =>
      lane.groups(units.soldiers, units.version, { ...view, cx, cy: cx });
    const far = new Float64Array(50000 * 7);
    for (let i = 0; i < 50000; i++)
      far.set([5000, 5000, i % 199, 123, 7, 5, 0], 7 * i);
    far.set([10, 10, 2, 123, 7, 5, 0, 11, 11, 2, 123, 8, 2, 1]);
    units.forces(far);
    far.fill(0);
    // A detailed soldier of each kind, then a different kind in the report.
    units.update([BLOWS | 32, 8, 8, 2, 123, 48, 8, 8, 2, 123], 1, 0);
    const [first] = soldiers();
    const near = asked;
    const [worker] = createLane(REACH.worker, unitRule).groups(
      units.workers,
      units.version,
      view,
    );
    const [distant] = soldiers(5000);
    const scratch = new Set();
    units.soldiers(
      () => true,
      (item: object) => scratch.add(item),
    );
    const battle = units
      .brawlers(24)
      .map((cell: { fighting: number; count: number }) => [
        cell.fighting,
        cell.count,
      ]);
    units.forces([10, 10, 2, 123, 4, 8, 0]);
    const [between] = soldiers();
    units.update([], 2, 300);
    const [next] = soldiers();
    allied = true;
    units.restage();
    units.update([], 2, 600);
    const [friend] = soldiers();
    units.release();
    units.update([], 2, 900);
    const [back] = soldiers();
    units.reset();
    units.update([], 3, 1200);
    return {
      near,
      count: first.count,
      fighting: first.fighting,
      kind: first.shares[0].kind,
      kinds: [...first.shares[0].kinds],
      worker: worker.count,
      distant: distant.count,
      objects: scratch.size,
      battle,
      between: between.count,
      next: [next.side, next.count, next.fighting, next.shares[0].kinds],
      friend: friend.side,
      back: back.count,
      empty: soldiers().length,
    };
  });
  expect(result).toEqual({
    near: 2,
    count: 7,
    fighting: 1,
    kind: 7,
    kinds: [
      [2, 1],
      [1, 1],
      [7, 5],
    ],
    worker: 2,
    distant: 249990,
    objects: 1,
    battle: [
      [1, 2],
      [0, 5],
    ],
    between: 7,
    next: [2, 8, 0, null],
    friend: 1,
    back: 8,
    empty: 0,
  });
});

test("an empty stretch of map keeps no ownership canvases and a return redraws the same land", async ({
  page,
}) => {
  const views = await page.evaluate(async () => {
    const module = "/navigation/landscape/holdings.js";
    const { initHoldings } = await import(module);
    const scene = document.createElement("canvas");
    scene.width = scene.height = 256;
    const ctx = scene.getContext("2d");
    if (!ctx) throw Error("2D unavailable");
    const pictures = new Set<HTMLCanvasElement>();
    const prototype = HTMLCanvasElement.prototype;
    prototype.getContext = new Proxy(prototype.getContext, {
      apply(target, canvas, args) {
        pictures.add(canvas);
        return Reflect.apply(target, canvas, args);
      },
    });
    const layer = initHoldings();
    const rows = new Float64Array([
      0, 0, 16, 0xff0000, 5000, 5000, 5016, 0xff00,
    ]);
    layer.update(rows, 16);
    rows.fill(0);
    const draw = (where: number, on = true) => {
      const plane = () => ctx.setTransform(8, 4, -8, 4, 128, 64 - where * 8);
      ctx.resetTransform();
      ctx.clearRect(0, 0, 256, 256);
      layer.draw(ctx, plane, 0.125, on);
      ctx.resetTransform();
      ctx.clearRect(0, 0, 256, 256);
      layer.draw(ctx, plane, 0.125, on);
      for (let i = 0; i < 20; i++) layer.ahead();
      return [...ctx.getImageData(128, 128, 1, 1).data];
    };
    const bytes = () =>
      [...pictures].reduce((n, c) => n + c.width * c.height * 4, 0);
    const home = draw(0),
      away = draw(2500),
      empty = bytes(),
      other = draw(5000);
    draw(5000, false);
    const hidden = bytes(),
      back = draw(0);
    layer.release();
    const closed = bytes();
    layer.update([0, 0, 16, 0xff], 16);
    layer.update([0, 0, 16, 0xff00], 16);
    const latest = draw(0);
    layer.update([]);
    const gone = draw(0);
    return { home, away, empty, other, hidden, back, closed, latest, gone };
  });
  expect(views.home[0]).toBeGreaterThan(0);
  expect(views.other[1]).toBeGreaterThan(0);
  expect(views.home).toEqual(views.back);
  expect(views.latest).toEqual(views.other);
  expect(views.away).toEqual([0, 0, 0, 0]);
  expect(views.gone).toEqual(views.away);
  expect([views.empty, views.hidden, views.closed]).toEqual([0, 0, 0]);
});

test("menu-only sheets stay cold and portraits survive closing their source", async ({
  page,
}) => {
  const art = (name: string) => ({
    page: name,
    x: 0,
    y: 0,
    width: 16,
    height: 16,
    page_width: 16,
    page_height: 16,
  });
  const png = new PNG({ width: 16, height: 16 });
  for (let i = 0; i < png.data.length; i += 4)
    png.data.set([0, 128, 255, 255], i);
  const body = PNG.sync.write(png);
  const requests: string[] = [];
  await page.route("**/asset-pack/**", (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path.endsWith(".json"))
      return route.fulfill({
        json:
          path === "/asset-pack/interface.json"
            ? {
                units: { 1234: art("portrait.png") },
                technologies: { 99: art("tech.png") },
              }
            : {},
      });
    requests.push(path);
    return route.fulfill({ contentType: "image/png", body });
  });
  const result = await page.evaluate(async () => {
    document.body.innerHTML =
      '<div id="bottom-panel"></div><div id="minimap"></div>';
    const images: ImageBitmap[] = [];
    window.createImageBitmap = new Proxy(window.createImageBitmap, {
      async apply(target, self, args) {
        const image: ImageBitmap = await Reflect.apply(target, self, args);
        images.push(image);
        return image;
      },
    });
    const module = "/interface/ui-art.js",
      menu = "/interface/menu/catalog.js";
    const { initArt, artReady, kindSprite, icon } = await import(module);
    initArt();
    await artReady;
    const { portraitIds } = await import(menu);
    portraitIds["Late"] = 1234;
    const pixels = [64, 96].map((n) => [
      ...kindSprite("Late", n).getContext("2d").getImageData(10, 10, 1, 1).data,
    ]);
    return {
      pixels,
      closed: images.map((i) => i.width),
      tech: icon("technologies", 99),
    };
  });
  expect(requests).toEqual(["/asset-pack/portrait.png"]);
  expect(result.closed).toEqual([0]);
  expect(result.pixels).toEqual([
    [0, 128, 255, 255],
    [0, 128, 255, 255],
  ]);
  expect(result.tech).toContain("/asset-pack/tech.png");
});

test("a wide forest feeds the grouping rule one cell at a time", async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const cells = "/navigation/landscape/resources/cells.js";
    const layout = "/navigation/landscape/layout/group.js";
    const { createCells } = await import(cells);
    const { createLane, REACH } = await import(layout);
    const resources = "/navigation/landscape/resources.js";
    const { resourceRule } = await import(resources);
    const stock = createCells(8);
    for (let n = 0; n < 20000; n++)
      stock.add(n % 2, 8 * (n % 200), 8 * Math.floor(n / 200), 3);
    const seen = new Set<object>();
    let visited = 0;
    const source = (
      near: (x: number, y: number) => boolean,
      add: (item: object) => void,
    ) =>
      stock.visit(near, (item: object) => {
        visited++;
        seen.add(item);
        add(item);
      });
    const lane = createLane(REACH.resource, resourceRule);
    const view = { cx: 800, cy: 400, unit: 0.25, width: 1024, height: 576 };
    const counts = (unit: number) => {
      const totals: [number, number] = [0, 0];
      for (const group of lane.groups(source, 1, { ...view, unit }))
        totals[group.side] = (totals[group.side] ?? 0) + group.count;
      return totals;
    };
    const full = counts(0.25),
      objects = seen.size;
    visited = 0;
    const near = counts(10),
      close = visited;
    return { full, objects, near, close, back: counts(0.25) };
  });
  expect(result.objects).toBe(1);
  expect(result.full).toEqual([30000, 30000]);
  expect(result.close).toBeGreaterThan(0);
  expect(result.close).toBeLessThan(20000);
  expect(result.near[0] + result.near[1]).toBe(3 * result.close);
  expect(result.back).toEqual(result.full);
});

test("far roads trace only nearby blocks and let them go after a pan", async ({
  page,
}) => {
  const counts = await page.evaluate(async () => {
    const name = "/navigation/roads.js";
    const { createRoads } = await import(name);
    const roads = createRoads();
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 80;
    const context = canvas.getContext("2d");
    if (!context) throw Error("Road test needs a 2D context");
    const tiles = [];
    for (let i = 0; i < 1000; i++) {
      const x = 256 * i + 128;
      tiles.push(x, 128, x + 1, 129, x + 1, 128, x + 2, 129);
    }
    let lines = 0;
    const original = Path2D.prototype.lineTo;
    Path2D.prototype.lineTo = function (x, y) {
      lines++;
      original.call(this, x, y);
    };
    roads.set([tiles, []]);
    function visit(block: number) {
      const matrix = new DOMMatrix([
        10,
        0,
        0,
        10,
        40 - 10 * (128 + block * 256),
        40 - 10 * 128,
      ]);
      roads.draw(context, matrix);
      return lines;
    }
    const route = [lines, visit(0), visit(0), visit(999), visit(0)];
    roads.release();
    return [...route, visit(0)];
  });
  expect(counts).toEqual([0, 1, 1, 2, 3, 4]);
});

test("the fine minimap borrows site positions and sees in-place edits", async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const { initMinimapView } = await import("/navigation/view.js" as string);
    const panel = document.createElement("div");
    panel.innerHTML =
      '<svg width="256" height="256"><g id="minimap-view"></g><g id="minimap-marks"></g></svg><button id="minimap-zoom"></button>';
    document.body.append(panel);
    const svg = panel.querySelector("svg");
    const layer = panel.querySelector("#minimap-marks");
    if (!svg || !layer) throw new Error("Missing minimap");
    const view = initMinimapView(svg, panel, () => {});
    view.update([512, 512], [256, 256]);
    svg.dispatchEvent(new WheelEvent("wheel", { deltaY: -950 }));
    view.wantsBuildings();
    const crossing = [1, 268, 256, 2, 0xffff00];
    view.actors([...crossing, 9, 256, 256, 1, 0xff0000]);
    const reference = layer.innerHTML;
    view.actors(crossing);
    const bytes = view.bytes;
    const rows = new Float64Array(4096 * 10);
    rows.set([1, 254, 254, 258, 258, 0, 0xff0000, 1, 1, 1]);
    for (let i = 1; i < 4096; i++)
      rows.set([i + 1, 2, 2, 4, 4, 0, 0, 0, 0, 2], i * 10);
    view.sites(rows);
    const same = layer.innerHTML === reference;
    for (let x = 0; x < 100; x++) {
      rows[1] = 252 + (x % 10);
      rows[3] = rows[1] + 4;
      view.sites(rows);
    }
    const moved = layer.innerHTML !== reference;
    const current = view.bytes;
    view.sites([]);
    const remaining = view.shown().records.length;
    return { same, moved, bytes, current, remaining };
  });
  expect(result.same).toBe(true);
  expect(result.moved).toBe(true);
  expect(result.current).toBe(result.bytes);
  expect(result.remaining).toBe(5);
});

test("trainer tabs follow living owned captains across selections", async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    document.body.innerHTML = '<div id="selection-heading"></div>';
    const path = "/interface/captain-panel.js";
    const { initCaptainPanel } = await import(path);
    initCaptainPanel();
    type Panel = {
      roster(rows: number[], stride: number): number;
      update(row: number[]): void;
    };
    const { aoeCaptain } = window as unknown as { aoeCaptain: Panel };
    const choose = document.getElementById("captain-trainer");
    const select = (id: number) =>
      aoeCaptain.update([id, ...Array(16).fill(0)]);
    const mode = () => document.getElementById("captain-panel")?.dataset.mode;
    select(11);
    choose?.click();
    let peak = 0;
    for (let id = 100; id < 300; id++) {
      select(id);
      choose?.click();
      const live = aoeCaptain.roster([11, 0, 0, 1, id, 0, 0, 1], 4);
      peak = Math.max(peak, live);
    }
    select(11);
    const kept = mode();
    aoeCaptain.roster([], 4);
    select(11);
    return { peak, kept, reset: mode() };
  });
  expect(result).toEqual({ peak: 2, kept: "trainer", reset: "army" });
});
