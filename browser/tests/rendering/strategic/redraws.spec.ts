import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("many changes between two frames cost the far view one redraw", async ({
  page,
}) => {
  await page.route("**/redraws-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/redraws-test");
  const redraws = await page.evaluate(async () => {
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initStrategic } = await import("/navigation/strategic.js");
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    const far = document.getElementById("strategic-scene");
    // The first frames also measure the panels, which may move a name.
    const settle = async () => {
      await new Promise((resolve) => setTimeout(resolve, 600));
      return Number(far?.dataset.redraws);
    };
    strategic.frame([1024, 1024, 500, 500, 1280, 720, 0.05, 1, 1]);
    const before = await settle();
    for (let score = 1; score <= 40; score++)
      window.dispatchEvent(
        new CustomEvent("aoe-scores", {
          detail: [0, 0, 1, 0, score, 0, 0, 0],
        }),
      );
    const atOnce = Number(far?.dataset.redraws) - before;
    return { atOnce, after: (await settle()) - before };
  });
  expect(redraws.atOnce).toBe(0);
  expect(redraws.after).toBeGreaterThan(0);
  expect(redraws.after).toBeLessThan(4);
});

test("a change between two frames of the game is drawn by the game's next frame alone", async ({
  page,
}) => {
  await page.route("**/redraws-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/redraws-test");
  const redraws = await page.evaluate(async () => {
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initStrategic } = await import("/navigation/strategic.js");
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    const far = document.getElementById("strategic-scene");
    const game = () =>
      strategic.frame([1024, 1024, 500, 500, 1280, 720, 0.05, 1, 1]);
    const wait = (ms: number) =>
      new Promise((resolve) => setTimeout(resolve, ms));
    for (let i = 0; i < 20; i++) {
      game();
      await wait(50);
    }
    // A slow game: 100 ms between its frames, a new score in each gap.
    let page = 0;
    for (let score = 1; score <= 10; score++) {
      window.dispatchEvent(
        new CustomEvent("aoe-scores", {
          detail: [0, 0, 1, 0, score, 0, 0, 0],
        }),
      );
      const before = Number(far?.dataset.redraws);
      await wait(100);
      page += Number(far?.dataset.redraws) - before;
      game();
    }
    return page;
  });
  expect(redraws).toBe(0);
});

test("men who moved cost the far view one redraw, when they are counted", async ({
  page,
}) => {
  await page.route("**/redraws-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/redraws-test");
  const seen = await page.evaluate(async () => {
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initStrategic } = await import("/navigation/strategic.js");
    // Eight soldiers of one enemy: tag, x, y, owner, colour.
    const men = (x: number) =>
      Array.from({ length: 8 }, () => [16, x, 500, 2, 0xff0000]).flat();
    let records = men(500);
    let revision = 1;
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => records, revision: () => revision },
    );
    const state = [1024, 1024, 500, 500, 1280, 720, 0.05, 1, 1];
    const frames = async (ms: number) => {
      let drawn = 0;
      for (const end = performance.now() + ms; performance.now() < end;) {
        if (strategic.frame(state)) drawn++;
        await new Promise((resolve) => setTimeout(resolve, 10));
      }
      return drawn;
    };
    const far = document.getElementById("strategic-scene");
    const armies = (): { x: number; count: number }[] =>
      JSON.parse(far?.dataset.symbols ?? "[]")
        .filter(({ layer }: { layer: string }) => layer === "armies")
        .map(({ x, count }: { x: number; count: number }) => ({
          x: Math.round(x),
          count,
        }));
    await frames(700);
    const before = armies();
    records = men(490);
    revision++;
    while (!strategic.frame(state))
      await new Promise((resolve) => setTimeout(resolve, 10));
    // They move on right after that count, and others are reported far away.
    records = men(480);
    revision++;
    strategic.forces([600, 500, 3, 0xff00, 1, 30, 0]);
    const drawn = await frames(700);
    const after = armies();
    // The same report again says nothing new.
    strategic.forces([600, 500, 3, 0xff00, 1, 30, 0]);
    return { before, drawn, after, again: await frames(700) };
  });
  expect(seen.before).toEqual([{ x: 640, count: 8 }]);
  expect(seen.drawn).toBe(1);
  expect(seen.after).toEqual([
    { x: 960, count: 30 },
    { x: 576, count: 8 },
  ]);
  expect(seen.again).toBe(0);
});

test("a man lost in the fog shows at the next draw, with the men of that moment", async ({
  page,
}) => {
  await page.route("**/redraws-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/redraws-test");
  const seen = await page.evaluate(async () => {
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initStrategic } = await import("/navigation/strategic.js");
    const men = (x: number) =>
      Array.from({ length: 8 }, () => [16, x, 500, 2, 0xff0000]).flat();
    let records = men(500);
    let revision = 1;
    const strategic = initStrategic(
      {
        disabled: false,
        canvas: document.createElement("canvas"),
        revision: 0,
        explored: () => true,
      },
      { records: () => records, revision: () => revision },
    );
    const state = [1024, 1024, 500, 500, 1280, 720, 0.05, 1, 1];
    const wait = () => new Promise((resolve) => setTimeout(resolve, 10));
    const frames = async (ms: number) => {
      let drawn = 0;
      for (const end = performance.now() + ms; performance.now() < end;) {
        if (strategic.frame(state)) drawn++;
        await wait();
      }
      return drawn;
    };
    // One is lost already: the panel that opens for them moves the menus, and
    // that draws the view again.
    strategic.update([], [], [], [8, 560, 500, 0, 9, 560, 500, 0]);
    strategic.update([], [], [], [9, 560, 500, 0]);
    await frames(700);
    // The men were counted just now when they move again and another is lost.
    records = men(490);
    revision++;
    while (!strategic.frame(state)) await wait();
    records = men(480);
    revision++;
    strategic.update([], [], [], []);
    const first = strategic.frame(state);
    const far = document.getElementById("strategic-scene");
    const armies = JSON.parse(far?.dataset.symbols ?? "[]")
      .filter(({ layer }: { layer: string }) => layer === "armies")
      .map(({ x, count }: { x: number; count: number }) => [
        Math.round(x),
        count,
      ])
      .sort(([a]: number[], [b]: number[]) => (a ?? 0) - (b ?? 0));
    return {
      first,
      threats: far?.dataset.threats,
      armies,
      again: await frames(700),
    };
  });
  expect(seen).toEqual({
    first: true,
    threats: "2",
    armies: [
      [576, 8],
      [832, 2],
    ],
    again: 0,
  });
});

test("men who moved leave the ground as painted, and every change of the ground shows", async ({
  page,
}) => {
  await page.route("**/redraws-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/redraws-test");
  const seen = await page.evaluate(async () => {
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initStrategic } = await import("/navigation/strategic.js");
    const men = (x: number) =>
      Array.from({ length: 8 }, () => [16, x, 500, 2, 0xff0000]).flat();
    let records = men(500);
    let revision = 1;
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => records, revision: () => revision },
    );
    const far = document.getElementById("strategic-scene") as HTMLCanvasElement;
    const paints = () => Number(far.dataset.landPaints);
    let x = 500;
    const frames = async (ms = 700) => {
      for (const end = performance.now() + ms; performance.now() < end;) {
        strategic.frame([1024, 1024, x, 500, 1280, 720, 0.05, 1, 1]);
        await new Promise((resolve) => setTimeout(resolve, 10));
      }
    };
    const march = async (to: number) => {
      records = men(to);
      revision++;
      const before = Number(far.dataset.redraws);
      await frames();
      return Number(far.dataset.redraws) - before;
    };
    // One number for each pixel: comparing single bytes takes seconds.
    const pixels = () => {
      const picture = far
        .getContext("2d")
        ?.getImageData(0, 0, far.width, far.height);
      return new Uint32Array(picture?.data.buffer ?? new ArrayBuffer(0));
    };
    const differs = (a: Uint32Array, b: Uint32Array) => {
      let count = Math.abs(a.length - b.length);
      for (let at = 0; at < a.length; at++) if (a[at] !== b[at]) count++;
      return count;
    };
    const realm = (from: number, colour: number) => {
      const rows: number[] = [];
      for (let y = 400; y < 600; y++) rows.push(from, y, from + 200, colour);
      return rows;
    };
    strategic.update([], [], [490, 490, 530, 510, 23], []);
    strategic.holdings(realm(400, 0x2_ff0000), 1);
    await frames();
    await march(505);
    const settled = paints();
    const drawn = (await march(490)) + (await march(480));
    const moved = paints() - settled;
    const kept = pixels();
    // Somewhere else and back: everything is painted anew.
    x = 520;
    await frames(200);
    x = 500;
    await frames(200);
    const anew = differs(kept, pixels());
    const changes: Record<string, number> = {};
    const change = async (name: string, apply: () => void) => {
      const before = pixels();
      apply();
      await frames();
      changes[name] = differs(before, pixels());
    };
    await change("land", () => strategic.holdings(realm(440, 0x3_00ff00), 1));
    await change("roads", () =>
      strategic.update([], [], [450, 490, 470, 510, 23], []),
    );
    await change("zone", () => {
      strategic.zone(
        7,
        [
          450, 450, 550, 450, 550, 450, 550, 550, 550, 550, 450, 550, 450, 550,
          450, 450,
        ],
      );
      strategic.seats([0, 1, 7, 500, 500, 0, 0, 0, 0, 1]);
    });
    await change("layer off", () =>
      document
        .querySelector<HTMLButtonElement>(
          '#strategic-layers [data-layer="ownership"]',
        )
        ?.click(),
    );
    // Whatever a switch changes, the kept ground of the old one never stays.
    const stale: string[] = [];
    for (const button of document.querySelectorAll<HTMLButtonElement>(
      "#strategic-layers [data-layer]",
    )) {
      await march(500 + (paints() % 9));
      const before = paints();
      button.click();
      await frames(300);
      if (paints() === before) stale.push(button.dataset["layer"] ?? "");
    }
    return { drawn, moved, anew, changes, stale };
  });
  expect(seen.drawn).toBeGreaterThanOrEqual(2);
  expect(seen.moved).toBe(0);
  expect(seen.anew).toBe(0);
  expect(seen.stale).toEqual([]);
  for (const [name, pixels] of Object.entries(seen.changes))
    expect(pixels, name).toBeGreaterThan(100);
});
