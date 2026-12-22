import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("strategic tokens retain identity, layers and fog-safe reports", async ({
  page,
}) => {
  await page.route("**/strategic-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/strategic-test");
  const result = await page.evaluate(async () => {
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initStrategic } = await import("/navigation/strategic.js");
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    const jobs: number[] = [];
    [3, 4, 5, 6, 2].forEach((count, kind) => {
      for (let n = 0; n < count; n++)
        jobs.push(
          100 + jobs.length,
          31,
          kind < 4 ? kind : -1,
          kind === 4 ? 1 : 0,
          -1,
        );
    });
    strategic.receive(
      [
        7,
        500,
        500,
        1,
        1,
        42,
        1,
        0,
        520,
        500,
        20,
        10,
        6,
        4,
        2,
        4,
        0x4191f5,
        8,
        530,
        500,
        0,
        0,
        -1,
        0,
        -1,
        NaN,
        NaN,
        0,
        0,
        0,
        0,
        0,
        23,
        0xf54141,
      ],
      [30, 480, 500, 0, 31, 25, 27, 4],
      [],
      [8, 530, 500, 23],
      jobs,
      [7, 520, 500],
    );
    strategic.resources(new Float64Array([2, 510, 500, 42, 0]));
    const state = [16000, 16000, 500, 500, 1280, 720, 0.03, 2];
    strategic.frame(state);
    const pick = strategic.entity(640, 360);
    const unchanged = strategic.frame(state);
    const armies = [...document.querySelectorAll(".army-token")];
    const buttons = armies.map((e) => e.textContent);
    const rims = armies.map((e) => {
      const style = getComputedStyle(e);
      return [style.borderTopColor, style.borderBottomColor];
    });
    const cardNode = document.querySelector<HTMLElement>(".steward-card");
    const card = `${cardNode?.textContent} ${cardNode?.ariaLabel}`;
    const bounds = [
      ...document.querySelectorAll(".army-token,.steward-card"),
    ].map((e) => {
      const r = e.getBoundingClientRect();
      return { x: r.x, y: r.y, width: r.width, height: r.height };
    });
    const canvas =
      document.querySelector<HTMLCanvasElement>("#strategic-scene");
    const context = canvas?.getContext("2d");
    if (!canvas || !context) throw new Error("Strategic canvas missing");
    // The order arrow runs from the General towards its goal, 20 tiles along x.
    const pixel = () => Array.from(context.getImageData(659, 370, 1, 1).data);
    const arrow = pixel();
    const armyLayer = document.querySelector<HTMLButtonElement>(
      '[data-layer="armies"]',
    );
    if (!armyLayer) throw new Error("Army layer missing");
    armyLayer.click();
    const hidden = pixel();
    armyLayer.click();
    const restored = pixel();
    strategic.resources(new Float64Array([]));
    strategic.frame(state);
    const retainedResources = canvas.dataset.resources;
    strategic.depleted(new Float64Array([42, 0]), true, false);
    strategic.resources(new Float64Array([2, 520, 500, 43, 0]));
    strategic.frame(state);
    const pendingResources = canvas.dataset.resources;
    strategic.depleted(new Float64Array([]), false, true);
    strategic.frame(state);
    const depletedResources = canvas.dataset.resources;
    strategic.update([], [], []);
    strategic.frame(state);
    const threats = canvas.dataset.threats;
    strategic.update([], [], [], [8, NaN, NaN, 23]);
    strategic.frame(state);
    const deadThreats = canvas.dataset.threats;
    strategic.reset();
    strategic.frame(state);
    return {
      pick,
      unchanged,
      buttons,
      rims,
      card,
      bounds,
      arrow,
      hidden,
      restored,
      retainedResources,
      pendingResources,
      depletedResources,
      threats,
      deadThreats,
      resetThreats: canvas.dataset.threats,
      remaining: document.querySelectorAll(".army-token,.steward-card").length,
    };
  });
  expect(result.pick).toBe(7);
  expect(result.unchanged).toBe(false);
  expect(result.buttons[0]).toContain("42");
  // Only your own Generals carry a card; a foreign army is its symbol alone.
  expect(result.rims.map(([, bottom]) => bottom)).toEqual([
    "rgb(65, 145, 245)",
  ]);
  for (const [top, bottom] of result.rims) expect(top).not.toBe(bottom);
  expect(result.card).toContain("25");
  expect(result.card).toContain("Food shortage");
  expect(result.card).toContain("2 idle");
  expect(result.remaining).toBe(0);
  for (let i = 0; i < result.bounds.length; i++) {
    const a = result.bounds[i];
    if (!a) throw new Error("Token missing");
    for (const b of result.bounds.slice(i + 1)) {
      expect(
        a.x + a.width <= b.x ||
          b.x + b.width <= a.x ||
          a.y + a.height <= b.y ||
          b.y + b.height <= a.y,
      ).toBe(true);
    }
  }
  expect(result.arrow).toEqual([255, 242, 176, 255]);
  expect(result.restored).toEqual(result.arrow);
  expect(result.hidden).not.toEqual(result.arrow);
  expect(result.retainedResources).toBe("1");
  // Node 42 is spent and node 43 arrived.
  expect(result.pendingResources).toBe("1");
  expect(result.depletedResources).toBe("1");
  expect(result.threats).toBe("1");
  expect(result.deadThreats).toBe("0");
  expect(result.resetThreats).toBe("0");
  const armies = page.getByRole("button", { name: /Armies/ });
  await expect(armies).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("F2");
  await expect(armies).toHaveAttribute("aria-pressed", "false");
  await armies.click();
  await expect(armies).toHaveAttribute("aria-pressed", "true");
});

test("far view keeps buildings and resource markers beyond the former row limits", async ({
  page,
}) => {
  await page.route("**/strategic-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/strategic-test");
  const counts = await page.evaluate(async () => {
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initStrategic } = await import("/navigation/strategic.js");
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    const sites = new Float64Array(3_000 * 10);
    const resources = new Float64Array(3_000 * 5);
    for (let i = 0; i < 3_000; i++) {
      const x = 470 + (i % 60),
        y = 470 + Math.floor(i / 60);
      sites.set(
        [i, x, y, x + 1, y + 1, i < 2_500 ? 5 : 1, 0xf54141, 0, -1, 1],
        i * 10,
      );
      resources.set([2, x, y, i, 0], i * 5);
    }
    strategic.settlements(sites);
    strategic.resources(resources);
    strategic.frame([1000, 1000, 500, 500, 1280, 720, 0.03, 2]);
    const canvas = document.querySelector<HTMLElement>("#strategic-scene");
    return [
      canvas?.dataset.fields,
      canvas?.dataset.borders,
      canvas?.dataset.resources,
    ];
  });
  expect(counts).toEqual(["2500", "500", "3000"]);
});

test("crowded last sightings show four type counts and a remaining unit total", async ({
  page,
}) => {
  await page.clock.install();
  await page.route("**/strategic-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/strategic-test");
  const counts = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { initStrategic } = await import("/navigation/strategic.js");
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    const seen = Array.from({ length: 2000 }, (_, i) => [
      i + 1,
      500 + (i % 30),
      500 + (i % 30),
      i % 5,
    ]).flat();
    const state = [16000, 16000, 500, 500, 1280, 720, 0.03, 2];
    strategic.update([], [], [], seen);
    strategic.frame(state);
    strategic.update([], [], [], [1, NaN, NaN, 0]);
    strategic.frame(state);
    const count = () =>
      document.getElementById("strategic-scene")?.dataset.threats;
    const kingdom = count();
    state[6] = 0.06;
    state[7] = 1;
    strategic.frame(state);
    return [kingdom, count()];
  });
  expect(counts).toEqual(["1999", "1999"]);
  const panel = page.getByRole("region", { name: "Units last seen" });
  await expect(panel).toBeVisible();
  await expect(panel.locator("li")).toHaveCount(4);
  await expect(panel.getByText("+399 more units")).toBeVisible();
  await expect(page.locator("#strategic-scene")).toHaveAttribute(
    "data-threats",
    "1999",
  );
  await page.keyboard.press("F4");
  await expect(panel).toBeHidden();
  await page.keyboard.press("F4");
  await expect(panel).toBeVisible();
  await page.clock.fastForward(120_001);
  await page.keyboard.press("F4");
  await page.keyboard.press("F4");
  await expect(panel).toBeHidden();
  await expect(page.locator("#strategic-scene")).toHaveAttribute(
    "data-threats",
    "0",
  );
});

test("settlement paths are built once on draw for the latest copied sites", async ({
  page,
}) => {
  await page.route("**/settlement-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<canvas></canvas>" }),
  );
  await page.goto("/settlement-test");
  const result = await page.evaluate(async () => {
    // @ts-expect-error Served browser module, outside the tooling project.
    const api = await import("/navigation/landscape/settlements.js");
    const layer = api.initSettlements();
    const context = document.createElement("canvas").getContext("2d");
    const paths: number[] = [];
    const rect = Path2D.prototype.rect;
    Path2D.prototype.rect = function (x, y, w, h) {
      paths.push(x);
      rect.call(this, x, y, w, h);
    };
    const draw = (left = 0) =>
      layer.draw(
        context,
        ([x, y]: [number, number]) => [x - left, y],
        true,
        300,
        150,
        1,
        () => undefined,
        0.1,
      ).fields;
    const site = new Float64Array([
      1, 10, 5, 14, 9, 5, 0, 1, -1, 1, 2, 800, 5, 804, 9, 5, 0, 1, -1, 1,
    ]);
    layer.update(site);
    site[1] = 11;
    layer.update(site);
    site.fill(0);
    const hidden = paths.length;
    const first = draw();
    const repeated = draw();
    const near = [...paths];
    const distant = draw(800);
    site.set([2, 20, 5, 24, 9, 5, 0, 1, -1, 1]);
    layer.update(site);
    const changed = draw();
    site[1] = 23;
    layer.update(site);
    layer.reset();
    return {
      hidden,
      first,
      repeated,
      near,
      distant,
      changed,
      reset: draw(),
      paths,
    };
  });
  expect(result).toEqual({
    hidden: 0,
    first: 1,
    repeated: 1,
    near: [11],
    distant: 1,
    changed: 1,
    reset: 0,
    paths: [11, 800, 20],
  });
});

test("minimap ownership votes need extra maps only for contested pixels", async ({
  page,
}) => {
  await page.route("**/votes-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<title>Votes</title>" }),
  );
  await page.goto("/votes-test");
  const result = await page.evaluate(async () => {
    // @ts-expect-error Served browser module, outside the tooling project.
    const { aggregatePixels } = await import("/minimap.js");
    const actors: number[] = [];
    for (let x = 0; x < 128; x++) {
      actors.push(2, x, 0, 3, 10, 1, x + 0.5, 0, 3, 42);
    }
    const original = window.Map;
    let maps = 0;
    function votes() {
      maps = 0;
      window.Map = new Proxy(original, {
        construct(target, args) {
          maps++;
          return Reflect.construct(target, args);
        },
      });
      try {
        return aggregatePixels(actors, (p: number[]) => p, 128, 1);
      } finally {
        window.Map = original;
      }
    }
    const plain = votes();
    const singleMaps = maps;
    actors.push(1, 0, 0, 2, 20, 2, 0, 0, 2, 21, 0, 0, 0, 5, 50);
    actors.push(0, 1, 0, 1, 40, 0, 1, 0, 1, 41, 0, 1, 0, 3, 77);
    actors.push(1, NaN, 0, 3, 4, 1, 128, 0, 3, 4, 2, 0);
    const mixed = votes();
    return {
      singleMaps,
      maps,
      n: mixed.length,
      first: plain[0],
      tie: mixed[0],
      majority: mixed[1],
    };
  });
  expect(result.first).toMatchObject({
    key: 0,
    owner: 3,
    colour: 10,
    count: 2,
    workers: 1,
    buildings: 1,
    units: 1,
    world: [0.25, 0],
  });
  expect(result.tie).toMatchObject({
    key: 0,
    owner: 2,
    colour: 20,
    count: 5,
    workers: 2,
    buildings: 2,
    units: 3,
    world: [0.1, 0],
  });
  expect(result.majority).toMatchObject({
    key: 1,
    owner: 3,
    colour: 10,
    count: 5,
    world: [1.1, 0],
  });
  expect(result.n).toBe(128);
  expect(result.singleMaps).toBeLessThanOrEqual(2);
  expect(result.maps).toBeLessThanOrEqual(4);
});

test("last sightings survive a reused HUD buffer and retire on return or death", async ({
  page,
}) => {
  await page.route("**/contacts-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<canvas></canvas>" }),
  );
  await page.goto("/contacts-test");
  const results = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { initContacts } = await import("/navigation/contacts.js");
    const contacts = initContacts();
    const context = document.querySelector("canvas")?.getContext("2d");
    if (!context) throw new Error("Missing contact canvas");
    const read = () => {
      const points: number[][] = [];
      contacts.draw(
        context,
        (point: number[]) => {
          points.push([...point]);
          return point;
        },
        300,
        150,
        1,
      );
      return points;
    };
    const buffer = new Float64Array([
      1, 10, 10, 0, 3, 30, 30, 0, 5, 50, 50, 0, 7, 70, 70, 0,
    ]);
    contacts.update(buffer);
    buffer.set([2, 20, 20, 0, 3, 31, 31, 0, 5, NaN, NaN, 0]);
    contacts.update(buffer.subarray(0, 12));
    const left = read();
    contacts.update([1, 11, 11, 0, 7, NaN, NaN, 0]);
    const returned = read();
    contacts.update([]);
    const gone = read();
    contacts.reset();
    contacts.update([]);
    return [left, returned, gone, read()];
  });
  expect(results).toEqual([
    [
      [10, 10],
      [70, 70],
    ],
    [
      [20, 20],
      [31, 31],
    ],
    [
      [20, 20],
      [31, 31],
      [11, 11],
    ],
    [],
  ]);
});
