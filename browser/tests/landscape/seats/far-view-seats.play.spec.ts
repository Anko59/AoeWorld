import { expect } from "@playwright/test";
import { test } from "../../../server.js";

const state = [8000, 8000, 500, 500, 1280, 720, 0.04, 1];
const ROAD = 23;
const BRIDGE = 20;
type Mark = {
  role: string;
  x: number;
  y: number;
  chip: string;
  line?: boolean;
};

// Boundary segments of the square [x0, x1] x [y0, y1], as the client holds a
// domain: horizontal runs, vertical unit steps, in no particular order.
function square(x0: number, y0: number, x1: number, y1: number): number[] {
  const edges = [x0, y0, x1, y0, x0, y1, x1, y1];
  for (let y = y1 - 1; y >= y0; y--)
    edges.push(x1, y, x1, y + 1, x0, y, x0, y + 1);
  return edges;
}

async function far(page: import("@playwright/test").Page) {
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas><section id="bottom-panel"><div id="commands"></div><div id="selection" data-count="0"></div></section>`,
    }),
  );
  await page.goto("/landscape-test");
  await page.evaluate(
    async ({ frame }) => {
      // @ts-expect-error Served browser module.
      const { initStrategic } = await import("/navigation/strategic.js");
      // @ts-expect-error Served browser module.
      const art = await import("/navigation/landscape/seats/medallion.js");
      await art.medallionsReady;
      const s = initStrategic(
        {
          disabled: true,
          canvas: document.createElement("canvas"),
          revision: 0,
        },
        { records: () => [], revision: () => 1 },
      );
      (window as unknown as { strategic: typeof s }).strategic = s;
      s.frame(frame);
    },
    { frame: state },
  );
}

test("seat chips, work names and placement boxes follow the rules", async ({
  page,
}) => {
  await page.route("**/landscape-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<canvas></canvas>" }),
  );
  await page.goto("/landscape-test");
  const rule = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const r = await import("/navigation/landscape/seats/rules.js");
    // @ts-expect-error Served browser module.
    const d = await import("/navigation/landscape/seats/domain.js");
    const outer = [0, 0, 20, 0, 20, 0, 20, 20, 20, 20, 0, 20, 0, 20, 0, 0];
    const hole = [5, 5, 15, 5, 15, 5, 15, 15, 15, 15, 5, 15, 5, 15, 5, 5];
    return {
      chips: [
        r.stewardChip(68, 100),
        r.stewardChip(-1, 100),
        r.stewardChip(5, 0),
      ],
      work: [23, 20, 7, 21, 15, 22, 14, 26, 1, 99].map(r.workLabel),
      steward: r.seatBox(r.SEAT_SIZE, "68/100"),
      bare: r.seatBox(r.SEAT_SIZE, ""),
      wide: r.seatBox(r.SITE_SIZE, "road to Elden"),
      rows: r.parseSeats([
        0, 5, 9, 10, 20, 68, 100, 0, 0, 0, 1, 6, 10, 30, 40, 23, 7, 8, 2, 0, 1,
        7, 11, 50, 60, -1, 0, 0, 0, 0,
      ]),
      loops: d.chainLoops(outer).length,
      points: d.chainLoops(outer)[0].length / 2,
      ringed: d.loopArea(d.chainLoops([...outer, ...hole])),
      reach: d.REACH,
    };
  });
  expect(rule.chips).toEqual(["68/100", "?/100", "5/100"]);
  expect(rule.work).toEqual([
    "road",
    "bridge",
    "walls",
    "walls",
    "gate",
    "gate",
    "tower",
    "tower",
    "house",
    "works",
  ]);
  // 32 px medallion; the chip widens the box and adds its row below.
  expect(rule.steward).toEqual({ half: 23, above: 16, below: 34 });
  expect(rule.bare).toEqual({ half: 16, above: 16, below: 16 });
  expect(rule.wide.half).toBe((13 * 6 + 10) / 2);
  expect(rule.rows).toHaveLength(3);
  expect(rule.rows[0]).toMatchObject({
    vassal: false,
    unit: 9,
    chip: "68/100",
  });
  expect(rule.rows[1].work).toEqual({ kind: 23, x: 7.5, y: 8.5, count: 2 });
  expect(rule.rows[2].work).toBeNull();
  // Segments chain into one closed loop; a hole is subtracted from the area.
  expect(rule.loops).toBe(1);
  expect(rule.points).toBe(5);
  expect(rule.ringed).toBe(300);
  expect(rule.reach).toBe(1.5);
});

test("far view: a Steward's gold domain, seat and n/100 chip; a Vassal's seat and line to its work", async ({
  page,
}, testInfo) => {
  await far(page);
  const canvas = page.locator("#strategic-scene");
  // Backing pixel (0.04 zoom, centre 500/500) of a world point.
  const at = (x: number, y: number): [number, number] => [
    640 + 2.56 * (x - 500 - (y - 500)),
    360 + 1.28 * (x - 500 + (y - 500)),
  ];
  const pixel = (p: [number, number]) =>
    page.evaluate(([x, y]) => {
      const c = document.querySelector<HTMLCanvasElement>("#strategic-scene");
      const data = c
        ?.getContext("2d")
        ?.getImageData(Math.round(x), Math.round(y), 1, 1).data;
      return Array.from(data ?? [0, 0, 0, 0]);
    }, p);
  await page.evaluate(
    ({ edges, seats }) => {
      const s = (
        window as unknown as {
          strategic: {
            zone(o: number, e: boolean, edges: Int32Array): void;
            seats(s: number[]): void;
            frame(f: number[]): void;
          };
        }
      ).strategic;
      s.zone(9, false, new Int32Array(edges));
      s.seats(seats);
    },
    {
      edges: square(490, 490, 510, 510),
      seats: [
        // Steward: building 5, unit 9, Town Center at (500, 500), 68 of 100.
        0,
        5,
        9,
        500,
        500,
        68,
        100,
        0,
        0,
        0,
        // Vassal: Castle at (540, 470) building a road at tile (560, 490).
        1,
        6,
        10,
        540,
        470,
        ROAD,
        560,
        490,
        1,
        0,
      ],
    },
  );
  await page.evaluate((f) => {
    (
      window as unknown as { strategic: { frame(s: number[]): void } }
    ).strategic.frame(f);
  }, state);
  await expect(canvas).toHaveAttribute("data-seats", "3");
  await expect(canvas).toHaveAttribute("data-domains", "1");
  const marks = await page.evaluate(() =>
    (
      document.querySelector("#strategic-scene") as unknown as {
        seatMarks: Mark[];
      }
    ).seatMarks.map((m) => ({ ...m })),
  );
  const steward = marks.find((m) => m.role === "steward");
  const vassal = marks.find((m) => m.role === "vassal");
  const site = marks.find((m) => m.role === "site");
  expect(steward?.chip).toBe("68/100");
  expect(vassal?.line).toBe(true);
  expect(site?.chip).toBe("road");
  // Medallions sit beside their building, not on it.
  const [tx, ty] = at(500, 500);
  expect(
    Math.hypot((steward?.x ?? 1e9) - tx, (steward?.y ?? 1e9) - ty),
  ).toBeLessThan(120);
  // The domain fill is gold over the bare ground; outside it the ground is bare.
  const inside = await pixel(at(508, 492));
  const outside = await pixel(at(560, 440));
  expect(
    (inside[0] ?? 0) - (inside[2] ?? 0),
    JSON.stringify(inside),
  ).toBeGreaterThan(25);
  expect(
    (outside[0] ?? 0) - (outside[2] ?? 0),
    JSON.stringify(outside),
  ).toBeLessThan(10);
  // A second kind of work reads its own name.
  await page.evaluate(
    ({ seats, frame }) => {
      const s = (
        window as unknown as {
          strategic: {
            zone(o: number, e: boolean, edges: Int32Array): void;
            seats(s: number[]): void;
            frame(f: number[]): void;
          };
        }
      ).strategic;
      s.seats(seats);
      s.frame(frame);
    },
    {
      seats: [
        0,
        5,
        9,
        500,
        500,
        68,
        100,
        0,
        0,
        0,
        1,
        6,
        10,
        540,
        470,
        BRIDGE,
        560,
        490,
        1,
        0,
      ],
      frame: state,
    },
  );
  const chips = await page.evaluate(() =>
    (
      document.querySelector("#strategic-scene") as unknown as {
        seatMarks: Mark[];
      }
    ).seatMarks.map((m) => m.chip),
  );
  expect(chips).toContain("bridge");
  await canvas.screenshot({ path: testInfo.outputPath("far-view-seats.png") });
});
