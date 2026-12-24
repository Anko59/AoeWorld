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
