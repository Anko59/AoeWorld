import { expect } from "@playwright/test";
import { test } from "../../server.js";

const MINE = 0x4191f5;
const state = [8000, 8000, 500, 500, 1280, 720, 0.04, 1];
type Unit = [kind: number, x: number, y: number, id: number, colour: number];
type Pick = {
  x: number;
  y: number;
  count: number;
  hostile?: boolean;
  kind: number;
  class: number;
};

// World tile that projects to backing pixel (sx, sy) with the state above.
const world = (sx: number, sy: number): [number, number] => {
  const a = (sx - 640) / 2.56;
  const b = (sy - 360) / 1.28;
  return [500 + (a + b) / 2, 500 + (b - a) / 2];
};
const group = (
  sx: number,
  sy: number,
  count: number,
  colour: number,
  kind = 2,
  flags = 0,
) =>
  Array.from({ length: count }, (): Unit => {
    const [x, y] = world(sx, sy);
    // Field 3 is the owning player; groups are binned per owner and cell.
    return [
      (kind + 1) * 16 + flags + (colour === MINE ? 8 : 0),
      x,
      y,
      colour === MINE ? 1 : 2,
      colour,
    ];
  });

async function far(
  page: import("@playwright/test").Page,
  css: number,
  units: Unit[],
  places: number[] = [],
) {
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:${css}px;height:${(css * 720) / 1280}px"></canvas><section id="bottom-panel"><div id="commands"></div><div id="selection" data-count="0"></div></section>`,
    }),
  );
  await page.goto("/landscape-test");
  await page.evaluate(
    async ({ frame, flat, rows }) => {
      // @ts-expect-error Served browser module.
      const { initStrategic } = await import("/navigation/strategic.js");
      const s = initStrategic(
        {
          disabled: true,
          canvas: document.createElement("canvas"),
          revision: 0,
        },
        { records: () => flat, revision: () => 1 },
      );
      s.settlements(rows);
      s.frame(frame);
    },
    { frame: state, flat: units.flat(), rows: places },
  );
  const canvas = page.locator("#strategic-scene");
  await expect(canvas).toHaveAttribute("data-picks", /./);
  return async () =>
    JSON.parse((await canvas.getAttribute("data-picks")) ?? "[]") as Pick[];
}

test("unit group occupancy follows CSS pixels when the canvas backing differs", async ({
  page,
}) => {
  // CSS width 640 against a 1280 backing store: scale 0.5. A building sits at the
  // spot where a half-scale (wrong) check of the small group would land.
  const [bx, by] = world(418, 242);
  const picks = await far(
    page,
    640,
    [...group(800, 500, 1, MINE)],
    [10, bx - 1, by - 1, bx + 1, by + 1, 0, MINE, 1, 109, 1],
  );
  const found = await picks();
  expect(
    found.map((p) => p.count),
    JSON.stringify(found),
  ).toEqual([1]);
  await expect(page.locator("#strategic-scene")).toHaveAttribute(
    "data-settlements",
    "1",
  );
});

test("only one actor scan is needed across camera animation frames", async ({
  page,
}) => {
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/landscape-test");
  const work = await page.evaluate(async (frame) => {
    Object.defineProperty(performance, "now", { value: () => 42 });
    // @ts-expect-error Served browser module.
    const { initStrategic } = await import("/navigation/strategic.js");
    let reads = 0;
    const s = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      {
        records: () => {
          reads++;
          return [];
        },
        revision: () => 1,
      },
    );
    const scene = document.getElementById("scene");
    const cockpit = document.getElementById("strategic-cockpit");
    if (!scene || !cockpit)
      throw new Error("Strategic scene or cockpit missing");
    const width = scene.clientWidth;
    const rect = cockpit.getBoundingClientRect.bind(cockpit);
    let synchronousMeasurements = 0;
    Object.defineProperty(scene, "clientWidth", {
      get() {
        synchronousMeasurements++;
        return width;
      },
    });
    cockpit.getBoundingClientRect = () => {
      synchronousMeasurements++;
      return rect();
    };
    for (let i = 0; i < 12; i++) {
      frame[2] = 500 + i;
      s.frame(frame);
    }
    return { scans: reads, synchronousMeasurements };
  }, state);
  expect(work.scans).toBe(1);
  expect(work.synchronousMeasurements).toBe(0);
});
