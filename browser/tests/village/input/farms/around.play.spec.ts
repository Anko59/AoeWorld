import { expect } from "@playwright/test";
import { test } from "../../../../server.js";
import { building, inputFixture, screen, selectWorker } from "../fixture.js";

/** Kind, x and y of a build order, which end it before the queued flag. */
function read(order: number[]) {
  const values: number[] = [];
  let value = 0,
    scale = 1;
  for (const byte of order.slice(1, -1)) {
    value += (byte & 127) * scale;
    scale *= 128;
    if (byte < 128) {
      values.push(value);
      value = 0;
      scale = 1;
    }
  }
  const [kind, x, y] = values.slice(-3).map((n, at) => (at ? n / 2 : n));
  return { kind, x: x ?? Number.NaN, y: y ?? Number.NaN };
}

test("Shift over a Mill lays farms around it, one beside the other, until no room is left", async ({
  page,
}, info) => {
  test.setTimeout(90_000);
  const renderer = info.project.name === "webgpu" ? "webgpu" : "webgl2";
  const commands = await inputFixture(page, renderer, [
    building(20, 4, 8198, 8188, 2),
  ]);
  const farms = () => commands.filter(([code]) => code === 8).map(read);
  await selectWorker(page);
  await page.locator("#build-menu").click();
  await expect(page.locator("#build-farm")).toHaveAttribute(
    "aria-description",
    /hold Shift over a Town Center or Mill/,
  );
  await page.locator("#build-farm").click();
  const mill = screen(8199, 8189);
  const scene = page.locator("#scene");
  await page.mouse.move(mill.x, mill.y);
  // Without Shift the farm lies under the pointer, on the Mill: no place for it.
  await expect(scene).toHaveAttribute("data-placement-valid", "false");
  await page.keyboard.down("Shift");
  await expect(scene).toHaveAttribute("data-placement-valid", "true");
  const hint = page.locator("#command-hint");
  const lays = /Click to lay the farm here/;
  await expect(hint).toHaveText(lays);
  // Over open ground nothing is asked for: the farm is under the pointer.
  const grass = screen(8186.5, 8186.5);
  await page.mouse.move(grass.x, grass.y);
  await expect(hint).toHaveText(/Left-click a green footprint/);
  // The Mill's roof stands before the ground behind it, and asks as well.
  await page.mouse.move(mill.x, mill.y - 50);
  await expect(hint).toHaveText(lays);
  await page.mouse.move(mill.x, mill.y);
  await expect(hint).toHaveText(lays);

  await page.mouse.click(mill.x, mill.y);
  await expect.poll(() => farms().length).toBe(1);
  await expect(scene).toHaveAttribute("data-order-mode", "build");
  // The server shows no foundation in this test: the next place must be another.
  await page.mouse.click(mill.x, mill.y);
  await expect.poll(() => farms().length).toBe(2);
  expect(farms()).toEqual([
    { kind: 5, x: 8197, y: 8182 },
    { kind: 5, x: 8192, y: 8187 },
  ]);

  for (let count = 3; count < 40; count++) {
    if ((await scene.getAttribute("data-placement-valid")) !== "true") break;
    await page.mouse.click(mill.x, mill.y);
    await expect.poll(() => farms().length).toBe(count);
    await page.evaluate(
      () =>
        new Promise((done) =>
          requestAnimationFrame(() => requestAnimationFrame(done)),
        ),
    );
  }
  await expect(scene).toHaveAttribute("data-placement-valid", "false");
  await expect(page.locator("#command-hint")).toHaveText(
    "No room is left for a farm around this building",
  );
  const laid = farms();
  expect(laid.length).toBeGreaterThanOrEqual(3);
  for (const [index, a] of laid.entries()) {
    expect(a.x < 8200 && a.x + 5 > 8198 && a.y < 8190 && a.y + 5 > 8188).toBe(
      false,
    );
    for (const b of laid.slice(index + 1))
      expect(Math.abs(a.x - b.x) < 5 && Math.abs(a.y - b.y) < 5).toBe(false);
  }
  const before = laid.length;
  await page.mouse.click(mill.x, mill.y);
  await page.keyboard.up("Shift");
  await expect(scene).toHaveAttribute("data-order-mode", "");
  expect(farms()).toHaveLength(before);
});
