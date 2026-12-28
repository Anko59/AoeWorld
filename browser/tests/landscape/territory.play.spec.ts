import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";

async function board(page: Page, extras = false) {
  await page.route("**/maps/test/provinces", (route) =>
    route.fulfill({
      json: {
        samples: 8,
        borders: [[0, 0, 1, 1]],
        cells: [[0, 64]],
        labels: [],
      },
    }),
  );
  await page.route("**/territory-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:100vw;height:100vh"></canvas>',
    }),
  );
  await page.goto("/territory-test");
  return page.evaluateHandle(async (withExtras) => {
    const { initStrategic } = await import(
      "/navigation/strategic.js" as string
    );
    const blue = 0x4191f5,
      red = 0xf54141;
    const fog = document.createElement("canvas");
    const mask = fog.getContext("2d");
    if (!mask) throw Error("Missing fog context");
    mask.fillStyle = "#0004";
    mask.fillRect(0, 0, fog.width, fog.height);
    const view = initStrategic(
      { disabled: false, canvas: fog, revision: 1, explored: () => true },
      {
        records: () => [40, 420, 420, 1, blue, 26, 580, 580, 1, blue],
        revision: () => 1,
      },
    );
    window.dispatchEvent(
      new CustomEvent("aoe-seats", {
        detail: {
          viewer: 1,
          seats: new Map([
            [1, { realm: "Home", colour: blue, stance: 2 }],
            [2, { realm: "Rival", colour: red, stance: 0 }],
          ]),
        },
      }),
    );
    view.skipReveal();
    view.terrain({ samples: 64, cells: new Uint8Array(4096).fill(0x80) });
    view.holdings(
      Array.from({ length: 100 }, (_, i) => [
        390,
        510 + i,
        490,
        0x1000000 + blue,
        510,
        390 + i,
        610,
        0x2000000 + red,
      ]).flat(),
    );
    if (withExtras) {
      view.provinceMap("test");
      view.update([], [], [], [1, 520, 520, 0]);
    }
    view.receive([], [], [420, 530, 430, 540, 23 | 256], [], [], []);
    view.settlements([
      1,
      448,
      538,
      452,
      542,
      0,
      blue,
      1,
      -1,
      1,
      2,
      540,
      440,
      544,
      444,
      0,
      red,
      0,
      -1,
      2,
      3,
      430,
      560,
      440,
      570,
      21,
      blue,
      1,
      -1,
      1,
    ]);
    view.resources([1, 500, 500, 1, 0]);
    view.zone(1, [390, 510, 490, 510]);
    view.frame([1000, 1000, 500, 500, innerWidth, innerHeight, 0.03125, 1]);
    return view;
  }, extras);
}

for (const width of [1920, 2560]) {
  test(`explored territory at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: (width * 9) / 16 });
    await board(page);
    await page.screenshot({
      path: `../reports/e2e/2320-after-land-${width}.png`,
    });
    const pixels = await read(page);
    expect(pixels.enemy.r - pixels.ground.r).toBeGreaterThan(32);
    expect(pixels.rim - pixels.enemy.r).toBeGreaterThan(20);
    expect(Math.abs(pixels.own.b - pixels.ground.b)).toBeLessThan(12);
    // A treaty softens the fill even if the camera and held runs stay fixed;
    // the rim keeps the colour the realm's units wear.
    const canvas = page.locator("#strategic-scene");
    const drawn = await canvas.getAttribute("data-redraws");
    await page.evaluate(() =>
      window.dispatchEvent(
        new CustomEvent("aoe-seats", {
          detail: {
            viewer: 1,
            seats: new Map([
              [1, { realm: "Home", colour: 0x4191f5, stance: 2 }],
              [2, { realm: "Rival", colour: 0xf54141, stance: 2 }],
            ]),
          },
        }),
      ),
    );
    await expect(canvas).not.toHaveAttribute("data-redraws", drawn ?? "");
    const ally = await read(page);
    expect(ally.enemy.r).toBeGreaterThan(ally.ground.r);
    expect(ally.enemy.r).toBeLessThan(pixels.enemy.r);
    expect(Math.abs(ally.rim - pixels.rim)).toBeLessThan(6);
  });
}

test("an update without sites keeps the towns already sent", async ({
  page,
}) => {
  const view = await board(page);
  const counts = await view.evaluate((strategic) => {
    const far = document.getElementById("strategic-scene");
    const redraw = () => {
      strategic.frame([1000, 1000, 500, 500, innerWidth, innerHeight, 0.05, 1]);
      return [far?.dataset.redraws, far?.dataset.settlements];
    };
    const first = redraw();
    strategic.settlements(null, []);
    const same = redraw();
    strategic.settlements([], []);
    return { first, same, none: redraw() };
  });
  expect(Number(counts.first[1])).toBeGreaterThan(0);
  expect(counts.same).toEqual(counts.first);
  expect(counts.none[1]).not.toBe(counts.first[1]);
});

async function read(page: Page) {
  // A change is drawn in the next frame, not inside the event that brought it.
  await page.evaluate(
    () =>
      new Promise((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(resolve)),
      ),
  );
  return page
    .locator("#strategic-scene")
    .evaluate((canvas: HTMLCanvasElement) => {
      const ctx = canvas.getContext("2d");
      if (!ctx) throw Error("Missing map context");
      const sample = (x: number, y: number) => {
        const [r = 0, g = 0, b = 0] = ctx.getImageData(
          canvas.width / 2 + x,
          canvas.height / 2 + y,
          1,
          1,
        ).data;
        return { r, g, b };
      };
      const picks: { layer: string; side: number }[] = JSON.parse(
        canvas.dataset.picks ?? "[]",
      );
      return {
        // Side 3 is a last sighting; it follows the threats layer.
        armies: picks.filter((p) => p.layer === "armies" && p.side !== 3)
          .length,
        workers: picks.filter((p) => p.layer === "workers").length,
        buildings: Number(canvas.dataset.settlements),
        resources: Number(canvas.dataset.forests),
        land: Number(canvas.dataset.holdingRuns),
        road: sample(-220, -40),
        wall: sample(-260, 0),
        own: sample(-240, 0),
        enemy: sample(240, 0),
        rim: Math.max(
          ...Array.from({ length: 8 }, (_, i) => sample(312 + i, 60).r),
        ),
        ground: sample(0, 100),
      };
    });
}

test("filters immediately redraw independent layers and survive a reload", async ({
  page,
}) => {
  await board(page, true);
  const toggle = async (key: string) =>
    page.locator(`[data-layer="${key}"]`).click();
  const first = await read(page);
  expect(first.armies).toBe(1);
  expect(first.workers).toBe(1);
  expect(first.buildings).toBeGreaterThan(0);
  expect(first.resources).toBeGreaterThan(0);
  const canvas = page.locator("#strategic-scene");
  await expect(canvas).toHaveAttribute("data-threats", "1");
  await toggle("threats");
  await expect(canvas).toHaveAttribute("data-threats", "0");
  await expect(canvas).toHaveAttribute("data-province-borders", "1");
  await toggle("provinces");
  await expect(canvas).toHaveAttribute("data-province-borders", "0");
  await toggle("provinces");
  await expect(canvas).toHaveAttribute("data-province-borders", "1");
  await toggle("armies");
  expect(await read(page)).toMatchObject({ armies: 0, workers: 1 });
  await toggle("economy");
  expect((await read(page)).workers).toBe(0);
  await toggle("buildings");
  expect((await read(page)).buildings).toBe(0);
  await expect(page.locator(".settlement-label")).toHaveCount(0);
  await toggle("resources");
  expect((await read(page)).resources).toBe(0);
  await toggle("roads");
  const off = await read(page);
  expect(off.road).not.toEqual(first.road);
  expect(off.wall).not.toEqual(first.wall);
  expect(first.road.r - off.road.r).toBeGreaterThan(0);
  expect(first.road.r - off.road.r).toBeLessThan(25);
  expect(Math.abs(first.wall.b - off.wall.b)).toBeLessThan(20);
  expect(off.land).toBeGreaterThan(0);
  await toggle("ownership");
  const hidden = await read(page);
  expect(hidden.land).toBe(0);
  expect(hidden.enemy).toEqual(hidden.ground);
  await board(page);
  expect(await read(page)).toMatchObject({
    armies: 0,
    workers: 0,
    buildings: 0,
    resources: 0,
    land: 0,
    road: hidden.road,
    wall: hidden.wall,
  });
  await toggle("buildings");
  expect((await read(page)).buildings).toBe(first.buildings);
});

test("one tile of enemy land still has a visible border at world zoom", async ({
  page,
}) => {
  const view = await board(page);
  const count = await view.evaluate((map) => {
    map.holdings([750, 250, 751, 0x2000000 + 0xf54141]);
    map.frame([1000, 1000, 500, 500, innerWidth, innerHeight, 0.006, 2]);
    const ctx = document
      .querySelector<HTMLCanvasElement>("#strategic-scene")
      ?.getContext("2d");
    if (!ctx) throw Error("Missing map context");
    // At this zoom (750,250) projects 192 pixels east of the camera.
    const data = ctx.getImageData(
      innerWidth / 2 + 187,
      innerHeight / 2 - 5,
      10,
      10,
    ).data;
    let red = 0;
    for (let i = 0; i < data.length; i += 4)
      if ((data[i] ?? 0) > (data[i + 1] ?? 0) + 40) red++;
    return red;
  });
  expect(count).toBeGreaterThan(5);
});

test("map presets change the view and keep my own switches", async ({
  page,
}) => {
  await board(page, true);
  const preset = page.getByRole("combobox", { name: "Map preset" });
  const scene = page.locator("#strategic-scene");
  await expect(preset).toHaveValue("Default");
  await page.keyboard.press("Shift+F9");
  await expect(preset).toHaveValue("Military");
  expect(await read(page)).toMatchObject({
    armies: 1,
    workers: 0,
    resources: 0,
  });
  await expect(scene).toHaveAttribute("data-threats", "1");
  await page.keyboard.press("Shift+F9");
  await expect(preset).toHaveValue("Economy");
  expect(await read(page)).toMatchObject({ armies: 0, workers: 1 });
  await expect(scene).toHaveAttribute("data-threats", "0");
  await page.keyboard.press("F2");
  await expect(preset).toHaveValue("Custom");
  await preset.selectOption("Political");
  expect(await read(page)).toMatchObject({
    armies: 0,
    workers: 0,
    resources: 0,
  });
  await expect(scene).toHaveAttribute("data-province-borders", "1");
  await board(page, true);
  await expect(preset).toHaveValue("Political");
  await page.keyboard.press("Shift+F9");
  await expect(preset).toHaveValue("Default");
  await preset.selectOption("Custom");
  expect(await read(page)).toMatchObject({ armies: 1, workers: 1 });
  await expect(scene).toHaveAttribute("data-threats", "0");
});
