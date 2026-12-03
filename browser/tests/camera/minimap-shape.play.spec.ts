import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";

type Point = [number, number];
type Frame = {
  width: number;
  height: number;
  stretch: boolean;
  inset?: Point;
};
/** `polygon`: the four unclamped ground corners, clockwise from top left. */
type Input = Frame & {
  polygon: Point[];
  world: Point;
  view: { zoom: number; center: Point };
};
/** CSS px from the top left of the drawn map. */
type Shape = {
  kind: "spot" | "inset" | "frame" | "cover" | "arrow";
  /** The locator brackets: never smaller than the minimum box. */
  box: { x: number; y: number; width: number; height: number };
  /** The true view, projected and cut (not clamped) at the world's border; a
   * frame also at the visible map's. The inner border itself for a cover. */
  polygon: Point[];
  /** Which brackets are drawn, in the order of the input polygon. */
  corners: boolean[];
  /** Outline of the arrowhead, its tip first. */
  arrow: Point[] | null;
};

const native: Frame = { width: 339.5, height: 184, stretch: true };
const square: Frame = { width: 139, height: 139, stretch: false };
const whole = (side: number) => ({
  world: [side, side] as Point,
  view: { zoom: 1, center: [side / 2, side / 2] as Point },
});

/** The ground a screen shows, as navigation.js present() derives it. */
function ground([x, y]: Point, zoom = 1, screen: Point = [1728, 1000]) {
  return (
    [
      [-1, -1],
      [1, -1],
      [1, 1],
      [-1, 1],
    ] as const
  ).map(([across, down]): Point => {
    const dx = (across * screen[0]) / (256 * zoom);
    const dy = (down * screen[1]) / (128 * zoom);
    return [x + dx + dy, y - dx + dy];
  });
}
function project(
  [x, y]: Point,
  { world, view, width, height }: Omit<Input, "polygon">,
): Point {
  const dx = ((x - view.center[0]) / world[0]) * view.zoom;
  const dy = ((y - view.center[1]) / world[1]) * view.zoom;
  return [(0.5 + (dx - dy) / 2) * width, (0.5 + (dx + dy) / 2) * height];
}
function unproject(
  [px, py]: Point,
  { world, view, width, height }: Omit<Input, "polygon">,
): Point {
  const across = (px / width - 0.5) / view.zoom;
  const down = (py / height - 0.5) / view.zoom;
  return [
    view.center[0] + (across + down) * world[0],
    view.center[1] + (down - across) * world[1],
  ];
}
/** 1 on the border of the diamond (or square), less inside it. */
function reach([px, py]: Point, width: number, height: number, diamond = true) {
  const across = Math.abs(px / width - 0.5) * 2;
  const down = Math.abs(py / height - 0.5) * 2;
  return diamond ? across + down : Math.max(across, down);
}
function middle(box: Shape["box"]): Point {
  return [box.x + box.width / 2, box.y + box.height / 2];
}
function distance([ax, ay]: Point, [bx, by]: Point) {
  return Math.hypot(ax - bx, ay - by);
}
function samePoints(actual: Point[], expected: Point[], within = 1e-6) {
  const apart = (from: Point[], to: Point[]) =>
    from.map((a) => Math.min(...to.map((b) => distance(a, b))));
  expect(Math.max(...apart(expected, actual))).toBeLessThan(within);
  expect(Math.max(...apart(actual, expected))).toBeLessThan(within);
}
/** A view of 16,384 tiles at camera zoom .02, 3.7 times as wide as the minimap
 * zoomed 90 times, with its top right corner at that px of the map. */
function wideView(map: Frame, right: number, top: number, centre?: Point) {
  const center: Point = centre ?? [8192, 8192];
  const world: Point = [16384, 16384];
  const base = { ...map, world, view: { zoom: 90, center } };
  const scale = 90 / (0.02 * 16384 * 256);
  const camera = unproject(
    [right - 1728 * scale * map.width, top + 2000 * scale * map.height],
    base,
  );
  return { ...base, polygon: ground(camera, 0.02) };
}

async function shapes<T extends Input>(page: Page, inputs: T[]) {
  await page.goto("/diagnostics.html");
  const plain: Input[] = inputs;
  const found = await page.evaluate(async (inputs): Promise<Shape[]> => {
    const { markerShape } = await import("/navigation/marker.js" as string);
    return inputs.map((input) => markerShape(input));
  }, plain);
  return inputs.map((input, index) => {
    const shape = found[index];
    if (!shape) throw new Error("Shape missing");
    return { input, shape };
  });
}

test("a large view is cut at the border of the world and drops the brackets beyond it", async ({
  page,
}) => {
  const base = { ...native, ...whole(2000) };
  const [east, around] = await shapes(page, [
    { ...base, polygon: ground([1960, 900], 0.05) },
    { ...base, polygon: ground([1050, 900], 0.01) },
  ]);
  if (!east || !around) throw new Error("Shape missing");
  for (const { shape } of [east, around]) expect(shape.kind).toBe("frame");
  expect(east.shape.corners).toEqual([true, true, false, true]);
  samePoints(
    east.shape.polygon,
    (
      [
        [1668.75, 878.75],
        [1938.75, 608.75],
        [2000, 670],
        [2000, 1172.5],
        [1981.25, 1191.25],
      ] as Point[]
    ).map((point) => project(point, base)),
  );
  expect(around.shape.corners).toEqual([false, false, false, false]);
  expect(around.shape.polygon.length).toBeGreaterThanOrEqual(8);
  for (const point of around.shape.polygon)
    expect(reach(point, base.width, base.height)).toBeLessThan(1 + 1e-6);
});

test("the bars beside a letterboxed map belong to the visible minimap", async ({
  page,
}) => {
  const wide = { ...square, inset: [60, 0] as Point };
  const [boxed, cover, arrow] = await shapes(page, [
    wideView(wide, 100, 40),
    wideView(wide, 400, -300),
    wideView(wide, -65, -300),
  ]);
  if (!boxed || !cover || !arrow) throw new Error("Shape missing");
  expect(boxed.shape.kind).toBe("frame");
  samePoints(
    boxed.shape.polygon,
    [
      [-60, 40],
      [100, 40],
      [100, 139],
      [-60, 139],
    ],
    0.01,
  );
  expect(cover.shape.kind).toBe("cover");
  expect(Math.min(...cover.shape.polygon.map(([x]) => x))).toBeLessThan(-50);
  expect(arrow.shape.kind).toBe("arrow");
});

test("a camera outside the world is located where it is, or pointed at", async ({
  page,
}) => {
  const camera: Point = [-40, 1000];
  const [beside, beyond] = await shapes(page, [
    { ...square, ...whole(2000), polygon: ground(camera) },
    { ...native, ...whole(2000), polygon: ground(camera) },
  ]);
  if (!beside || !beyond) throw new Error("Shape missing");
  // The letterboxed square still shows this place; the native diamond does not.
  expect(beside.shape.kind).toBe("spot");
  expect(beside.shape.polygon).toEqual([]);
  expect(
    distance(middle(beside.shape.box), project(camera, beside.input)),
  ).toBeLessThan(0.71);
  expect(beyond.shape.kind).toBe("arrow");
});
