import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { stillMap, type Still } from "./still-map.js";

for (const [frame, width, height] of [
  ["native", 30, 20],
  ["square", 28, 20],
] as const)
  test(`the ${frame} marker keeps its box and strokes at every minimap zoom`, async ({
    page,
  }) => {
    await stillMap(page, frame);
    const looks = await page.evaluate(async () => {
      const still = Reflect.get(window, "still") as Still;
      const looks = [];
      for (const zoom of [1, 64]) {
        still.wheel(zoom);
        still.present(9000.25, 8000.75, 3, 16384);
        await still.frames(2);
        looks.push(still.drawn());
      }
      return looks;
    });
    const [whole, close] = looks;
    if (!whole || !close) throw new Error("Marker missing");
    for (const look of looks) {
      expect(look.kind).toBe("spot");
      // Filled casings may reach past the box; strokes are not measured.
      expect(look.width).toBeGreaterThan(width - 0.5);
      expect(look.width).toBeLessThan(width + 9);
      expect(look.height).toBeGreaterThan(height - 0.5);
      expect(look.height).toBeLessThan(height + 9);
      expect(look.strokes.length).toBeGreaterThan(0);
      for (const [across, down] of look.strokes)
        expect(Math.abs(across - down)).toBeLessThan(0.02);
    }
    expect(close.strokes).toEqual(whole.strokes);
    expect(Math.abs(close.width - whole.width)).toBeLessThan(0.5);
    expect(Math.abs(close.height - whole.height)).toBeLessThan(0.5);
  });

test("a view dragged off the zoomed minimap is replaced by an arrow inside it", async ({
  page,
}) => {
  await stillMap(page, "native");
  const map = await page.evaluate(async () => {
    const still = Reflect.get(window, "still") as Still;
    still.wheel(8);
    still.present(1000, 1000);
    await still.frames(2);
    return still.map;
  });
  const x = Math.round(map.left + map.width / 2);
  const y = Math.round(map.top + map.height / 2);
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 300, y, { steps: 6 });
  await page.mouse.up();
  const look = await page.evaluate(async () => {
    const still = Reflect.get(window, "still") as Still;
    still.present(1000, 1000);
    await still.frames(2);
    return still.drawn();
  });
  expect(look.kind).toBe("arrow");
  expect(look.pulse, "dragging the minimap is not a jump").toBeNull();
  expect(look.width).toBeLessThan(20);
  expect(look.x - x).toBeLessThan(-100);
  expect(
    Math.abs(look.x - x) / (map.width / 2) +
      Math.abs(look.y - y) / (map.height / 2),
  ).toBeLessThan(1);
});

test("a pan moves a small marker without rewriting an outline", async ({
  page,
}) => {
  await stillMap(page, "native");
  const seen = await page.evaluate(async () => {
    const still = Reflect.get(window, "still") as Still;
    const root = document.getElementById("minimap-marker");
    if (!root) throw new Error("#minimap-marker is missing");
    const seen = [];
    for (const zoom of [1, 0.2]) {
      still.present(...still.at(30, 10), zoom);
      await still.frames(2);
      const observer = new MutationObserver(() => {});
      observer.observe(root, { attributes: true, subtree: true });
      // Fractions of a px: the exact place moves, the brackets snap.
      for (let step = 1; step <= 20; step++)
        still.present(...still.at(30 + step * 0.37, 10 + step * 0.23), zoom);
      const names = observer
        .takeRecords()
        .map((change) => change.attributeName);
      observer.disconnect();
      const outlines = names.filter(
        (name) => name === "d" || name === "points",
      );
      const { kind } = still.drawn();
      seen.push({ kind, outlines: outlines.length, moved: names.length > 0 });
    }
    return seen;
  });
  expect(seen).toEqual([
    { kind: "spot", outlines: 0, moved: true },
    { kind: "inset", outlines: 0, moved: true },
  ]);
});
