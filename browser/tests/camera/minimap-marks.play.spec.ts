import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { pixels, stillMap, type Still } from "./still-map.js";

test("rival forces show in a shared place, inside the outline of own ones", async ({
  page,
}) => {
  await stillMap(page, "native");
  const seen = await page.evaluate(async () => {
    const still = Reflect.get(window, "still") as Still;
    const own = { kind: 8, owner: 5, colour: 0x0000ff };
    const rival = { kind: 0, owner: 2, colour: 0xff0000 };
    const [x, y] = still.at(-20, 10);
    const ours = [8, x, y, own.owner, own.colour];
    const theirs = [0, x, y, rival.owner, rival.colour];
    still.present(...still.at(0, -80));
    // The rival arrives last and is one against four.
    still.overview([
      ...[ours, ours, ours, ours].flat(),
      ...still.block([40, 10], [8, 8], own),
      ...still.block([48, 10], [8, 8], rival),
      ...theirs,
    ]);
    await still.frames(2);
    const marks = document.getElementById("minimap-marks");
    if (!marks) throw new Error("#minimap-marks is missing");
    const order = [...marks.querySelectorAll("*")]
      .filter((node) => node instanceof SVGGeometryElement)
      .map((node) => getComputedStyle(node).fill.match(/[\d.]+/g) ?? [])
      .map(([red, , blue]) => Number(blue ?? 0) - Number(red ?? 0))
      .filter((difference) => Math.abs(difference) > 100)
      .map((difference) => (difference > 0 ? "own" : "rival"));
    const owner = document
      .querySelector('#minimap-entities rect[data-count="5"]')
      ?.getAttribute("data-player");
    return { map: still.map, order, owner };
  });
  // The counted pixel keeps its majority owner; only the drawing shows both.
  expect(seen.owner).toBe("5");
  expect(seen.order).toContain("own");
  expect(seen.order).toContain("rival");
  expect(seen.order.lastIndexOf("own")).toBeLessThan(
    seen.order.indexOf("rival"),
  );
  const colour = await pixels(page);
  const reach = [-3, -2, -1, 0, 1, 2, 3];
  const around = reach.flatMap((across) =>
    reach.map((down) =>
      colour(
        seen.map.left + seen.map.width / 2 - 20 + across,
        seen.map.top + seen.map.height / 2 + 10 + down,
      ),
    ),
  );
  expect(
    around.filter(({ red, blue }) => red > 190 && blue < 90).length,
    "the rival",
  ).toBeGreaterThanOrEqual(4);
  expect(
    around.filter(({ red, blue }) => blue > red + 30 && blue > 90).length,
    "the pale outline of the own ones",
  ).toBeGreaterThan(3);
});

test("six joined buildings of one player are a town, fewer or scattered are not", async ({
  page,
}) => {
  await stillMap(page, "native");
  const seen = await page.evaluate(async () => {
    const still = Reflect.get(window, "still") as Still;
    still.present(...still.at(0, -80));
    const group = (
      count: number,
      [right, down]: [number, number],
      apart = 2,
      owner = 1,
      kind = 9,
    ) =>
      Array.from({ length: count }, (_, index) => [
        kind,
        ...still.at(
          right + (index % 3) * apart,
          down + Math.floor(index / 3) * apart,
        ),
        owner,
        0x0000ff,
      ]).flat();
    const towns = async (records: number[]) => {
      still.overview(records);
      await still.frames(1);
      const marks = document.getElementById("minimap-marks");
      if (!marks) throw new Error("#minimap-marks is missing");
      return [...marks.querySelectorAll("[data-town]")];
    };
    const sizes = async (records: number[]) =>
      (await towns(records)).map((node) => node.getAttribute("data-town"));
    const counts = {
      five: await sizes(group(5, [0, 0])),
      six: await sizes(group(6, [0, 0])),
      rival: await sizes(group(6, [0, 0], 2, 2, 1)),
      scattered: await sizes(group(6, [0, 0], 30)),
      twoPlayers: await sizes([
        ...group(3, [0, 0], 2, 1),
        ...group(3, [0, 2], 2, 2, 1),
      ]),
      units: await sizes(group(12, [0, 0], 2, 1, 8)),
      two: await sizes([...group(6, [-40, 0]), ...group(7, [40, 0])]),
      none: await sizes([]),
    };
    const keep = async (owner: number, kind: number) => {
      const [town] = await towns(group(6, [0, 0], 2, owner, kind));
      const box = town?.getBoundingClientRect();
      return [box?.width ?? 0, box?.height ?? 0];
    };
    return {
      counts: { ...counts, two: counts.two.sort() },
      size: [...(await keep(1, 9)), ...(await keep(2, 1))],
    };
  });
  expect(seen.counts).toEqual({
    five: [],
    six: ["6"],
    rival: ["6"],
    scattered: [],
    twoPlayers: [],
    units: [],
    two: ["6", "7"],
    none: [],
  });
  for (const size of seen.size) {
    expect(size).toBeGreaterThan(5);
    expect(size).toBeLessThan(14);
  }
});
