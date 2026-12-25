import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";

test("the province layer shows package borders and names only at far zoom", async ({
  page,
}) => {
  expect((await page.request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  // The first province request fails; the far view retries on its own.
  let provinceRequests = 0;
  await page.route(`**/maps/*/provinces`, (route) => {
    provinceRequests++;
    if (provinceRequests === 1) return route.fulfill({ status: 503 });
    return route.continue();
  });
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  const hash = process.env["AOE_E2E_LANDSCAPE_HASH"];
  if (!hash)
    throw new Error("The disposable E2E stack supplies a prepared map");
  await page.evaluate(async (hash) => {
    const response = await fetch(`/maps/${hash}`, {
      method: "POST",
      headers: {
        "x-aoeworld-controller-token":
          localStorage.getItem("aoeworld.resume-token") ?? "",
      },
    });
    if (!response.ok) throw new Error(await response.text());
  }, hash);
  await expect(page.locator("#connection")).toHaveText(/reconnect/);
  await page.getByRole("button", { name: "Menu", exact: true }).click();
  await page.getByRole("button", { name: "Reconnect to server" }).click();
  await expect(page.locator("#minimap")).toHaveAttribute("data-map-hash", hash);
  await page.evaluate(() => {
    // Fit the larger provinces' label anchors between the HUD panels.
    location.hash = "x=256&y=256&zoom=.025";
  });

  const scene = page.locator("#strategic-scene");
  // The player's start is held without a Governor: its province is ungoverned.
  await expect(scene).toHaveAttribute("data-province-fills", /^[1-9]/);
  expect(provinceRequests).toBeGreaterThanOrEqual(2);
  // Ground nobody of yours has seen shows no border; without the fog all do.
  const pieces = async () =>
    Number(await scene.getAttribute("data-province-borders"));
  const explored = await pieces();
  await page.getByRole("button", { name: "Menu", exact: true }).click();
  await page.locator("#see-everything").click();
  await page.keyboard.press("Escape");
  await expect.poll(pieces).toBeGreaterThan(explored);
  await expect(scene).toHaveAttribute("data-province-labels", /^[1-9]/);
  expect(
    await scene.evaluate((canvas: HTMLCanvasElement) => {
      const context = canvas.getContext("2d");
      if (!context) return false;
      const pixels = context.getImageData(
        0,
        0,
        canvas.width,
        canvas.height,
      ).data;
      // The light fill of a province name must reach the visible canvas.
      for (let i = 0; i < pixels.length; i += 4) {
        if (pixels[i] === 247 && pixels[i + 1] === 223 && pixels[i + 2] === 168)
          return true;
      }
      return false;
    }),
  ).toBe(true);
  // One switch hides the whole layer: fills, borders and names.
  const layer = page.getByRole("button", { name: /^Provinces/ });
  await expect(layer).toHaveAttribute("aria-pressed", "true");
  for (const shown of [/^0$/, /^[1-9]/]) {
    await layer.click();
    for (const part of ["fills", "borders", "labels"])
      await expect(scene).toHaveAttribute(`data-province-${part}`, shown);
  }
});

test("a province is owned by your Governor, else held by most buildings", async ({
  page,
}) => {
  await page.goto("/?play=1");
  const states = await page.evaluate(async () => {
    const { holders } = await import(
      "/navigation/landscape/provinces/fills.js" as string
    );
    // Four provinces in a row of a 4x1 strip; rows of ten values per building.
    const grid = new Uint32Array(16);
    grid.set([1, 2, 3, 4]);
    const row = (x: number, mine: number) => [
      0,
      x,
      0,
      x,
      0,
      0,
      mine ? 1 : 2,
      mine,
      0,
      mine ? 1 : 2,
    ];
    const buildings = [
      ...row(0, 1), // yours with a Governor, outnumbered by a rival
      ...row(0, 0),
      ...row(0, 0),
      ...row(1, 1), // yours without a Governor
      ...row(2, 0), // a rival's
    ];
    const held = holders(buildings, grid, 4, 4, new Set([1]));
    return [1, 2, 3, 4].map((id) => held.get(id)?.state ?? "none");
  });
  expect(states).toEqual(["owned", "ungoverned", "enemy", "none"]);
});

test("your province is a paler tint of your colour and says so while it has no Governor", async ({
  page,
}) => {
  await page.route("**/maps/two/provinces", (route) =>
    route.fulfill({
      json: {
        samples: 16,
        borders: [[8, 0, 8, 16]],
        cells: Array.from({ length: 32 }, (_, i) => [1 + (i % 2), 8]),
        labels: [
          { at: { x: 200, y: 500 }, area: 500000, name: "Westmark" },
          { at: { x: 800, y: 500 }, area: 500000, name: "Eastmark" },
        ],
      },
    }),
  );
  await page.route("**/two-provinces", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/two-provinces");
  await page.evaluate(async () => {
    const { initStrategic } = await import(
      "/navigation/strategic.js" as string
    );
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 1 },
    );
    // One house of yours in each province; a Governor sits in the first.
    const house = (id: number, x: number) => [
      ...[id, x, 300, x + 2, 302, 1, 0x4191f5, 1, -1, 1],
    ];
    strategic.settlements([...house(1, 300), ...house(2, 700)], [1]);
    strategic.provinceMap("two");
    Object.assign(window, {
      drawTwo: () =>
        strategic.frame([1000, 1000, 500, 500, 1280, 720, 0.018, 2]),
      // A map half as wide as it is tall, under the same square grid.
      drawTall: () =>
        strategic.frame([500, 1000, 500, 500, 1280, 720, 0.018, 2]),
    });
  });
  const scene = page.locator("#strategic-scene");
  await expect
    .poll(async () => {
      await page.evaluate(() =>
        (window as unknown as { drawTwo(): void }).drawTwo(),
      );
      return scene.getAttribute("data-province-fills");
    })
    .toBe("2");
  await expect(scene).toHaveAttribute("data-province-labels", "2");
  await expect(scene).toHaveAttribute("data-province-vacancies", "1");
  const tints = () =>
    scene.evaluate((canvas: HTMLCanvasElement) => {
      const tint = (x: number, y: number) => {
        const left = Math.round(640 + (x - y) * 1.152);
        const top = Math.round(360 + (x + y - 1000) * 0.576);
        const at = canvas.getContext("2d")?.getImageData(left, top, 1, 1).data;
        return (at?.[2] ?? 0) - (at?.[0] ?? 0);
      };
      return [tint(400, 700), tint(600, 700)];
    });
  const [west = 0, east = 0] = await tints();
  expect(west).toBeGreaterThan(east + 5);
  await page.evaluate(() =>
    (window as unknown as { drawTall(): void }).drawTall(),
  );
  await expect(scene).toHaveAttribute("data-province-vacancies", "1");
  // Seen from the west half, where the narrow map lies.
  expect((await tints())[0]).toBe(west);
});

test("borders and names show on explored ground only and follow the scouts", async ({
  page,
}) => {
  await page.route("**/maps/two/provinces", (route) =>
    route.fulfill({
      json: {
        samples: 16,
        // Between the two, and along the east and the south edge of the map.
        borders: [
          [8, 0, 8, 16],
          [16, 0, 16, 16],
          [0, 16, 16, 16],
        ],
        cells: Array.from({ length: 32 }, (_, i) => [1 + (i % 2), 8]),
        labels: [
          { at: { x: 200, y: 500 }, area: 500000, name: "Westmark" },
          { at: { x: 800, y: 500 }, area: 500000, name: "Eastmark" },
        ],
      },
    }),
  );
  await page.route("**/two-provinces", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<link rel="stylesheet" href="/interface/game.css">
        <canvas id="scene" style="width:1280px;height:720px"></canvas>
        <svg id="fog-test"><image id="minimap-terrain"/></svg>`,
    }),
  );
  await page.goto("/two-provinces");
  await page.evaluate(async () => {
    const load = (path: string) => import(path);
    const { initFogMap } = await load("/navigation/fog.js");
    const { initStrategic } = await load("/navigation/strategic.js");
    const fog = initFogMap(document.getElementById("fog-test"));
    const strategic = initStrategic(fog, {
      records: () => [],
      revision: () => 1,
    });
    strategic.provinceMap("two");
    const columns = (from: number, to: number, seen: number) =>
      Array.from({ length: 256 * (to - from) }, (_, i) => {
        const x = from + (i % (to - from));
        return (x + 256 * Math.floor(i / (to - from))) | (seen << 16);
      });
    Object.assign(window, {
      explore: (from: number, to: number, seen: number, disabled = false) => {
        fog(disabled, columns(from, to, seen));
        strategic.frame([1000, 1000, 500, 500, 1280, 720, 0.018, 2]);
      },
    });
  });
  const scene = page.locator("#strategic-scene");
  const show = async (...seen: [number, number, number, boolean?]) => {
    await page.evaluate((args) => {
      const { explore } = window as unknown as {
        explore(...args: unknown[]): void;
      };
      explore(...args);
    }, seen);
    return [
      await scene.getAttribute("data-province-borders"),
      await scene.getAttribute("data-province-labels"),
      // The border's gold on the line between the two provinces.
      await scene.evaluate((canvas: HTMLCanvasElement) => {
        const context = canvas.getContext("2d");
        if (!context) throw new Error("Missing far view context");
        const { data } = context.getImageData(630, 350, 20, 20);
        let most = 0;
        for (let at = 0; at < data.length; at += 4)
          most = Math.max(most, (data[at] ?? 0) - (data[at + 2] ?? 0));
        return most > 60;
      }),
    ];
  };
  await expect.poll(() => show(0, 256, 2)).toEqual(["48", "2", true]);
  expect(await show(0, 0, 2)).toEqual(["0", "0", false]);
  // The west half alone: its name and its coast, and not yet the border.
  expect(await show(0, 128, 2)).toEqual(["8", "1", false]);
  expect(await show(0, 130, 2)).toEqual(["24", "1", true]);
  // Seen before and out of sight now is still explored.
  expect(await show(0, 130, 1)).toEqual(["24", "1", true]);
  expect(await show(0, 0, 2, true)).toEqual(["48", "2", true]);
});
