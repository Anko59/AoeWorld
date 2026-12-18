import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";
import { landPage, type Land } from "./land/land-page.js";

test("blur releases held camera keys without stale impulse movement", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  await page.mouse.move(600, 300);
  await page.keyboard.down("ArrowRight");
  await page.evaluate(() => {
    window.dispatchEvent(new Event("blur"));
  });
  await page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
      ),
  );
  const camera = await page.locator("#world-position").innerText();
  await page.waitForTimeout(150);
  expect(await page.locator("#world-position").innerText()).toBe(camera);
  await page.keyboard.up("ArrowRight");
});

for (const stop of [
  { target: "document", type: "pointerleave" },
  { target: "document", type: "mouseleave" },
  { target: "document", type: "mouseout" },
  { target: "window", type: "blur" },
  { target: "document", type: "visibilitychange" },
] as const) {
  test(`edge panning stops on ${stop.target} ${stop.type} until the pointer moves`, async ({
    page,
    request,
  }) => {
    expect((await request.post("/maps/reset")).status()).toBe(204);
    await gameAssets(page);
    await page.goto("/?play=1");
    await expect(page.locator("#connection")).toHaveText("connected");
    const minimap = page.locator("#minimap");
    const camera = () =>
      minimap.evaluate((map) => [
        Number(map.getAttribute("data-camera-x")),
        Number(map.getAttribute("data-camera-y")),
      ]);
    const width = page.viewportSize()?.width ?? 1280;
    const initial = await camera();
    await page.mouse.move(width - 2, 300);
    await expect.poll(async () => (await camera())[0]).not.toBe(initial[0]);

    await page.evaluate(({ target, type }) => {
      if (type === "visibilitychange") {
        Object.defineProperty(document, "hidden", {
          configurable: true,
          value: true,
        });
      }
      const eventTarget = target === "document" ? document : window;
      // A mouseout with no related element is the pointer leaving the page.
      eventTarget.dispatchEvent(
        type === "mouseout"
          ? new MouseEvent(type, { relatedTarget: null })
          : new Event(type),
      );
    }, stop);
    const stopped = await camera();
    await page.waitForTimeout(1000);
    expect(await camera()).toEqual(stopped);

    await page.mouse.move(600, 300);
    await page.mouse.move(width - 2, 300);
    await expect.poll(async () => (await camera())[0]).not.toBe(stopped[0]);
  });
}

test("the minimap keeps control focus during raster refinement", async ({
  page,
}) => {
  await landPage(page, "square", { showControls: true });
  const panel = page.locator("#minimap");
  const grid = page.locator("#grid");
  await page.evaluate(() => {
    const land = Reflect.get(window, "land") as Land;
    const coarse = land.hold();
    const fine = land.hold();
    Reflect.set(window, "releaseRaster", {
      coarse: () => coarse.release(land.raster(8, () => 8 << 4)),
      fine: () => fine.release(land.raster(64, () => 8 << 4)),
    });
    void land.open({ coarse: coarse.reply, fine: fine.reply });
  });
  const release = (stage: "coarse" | "fine") =>
    page.evaluate((name) => {
      const controls = Reflect.get(window, "releaseRaster") as Record<
        typeof name,
        () => void
      >;
      controls[name]();
    }, stage);

  await grid.focus();
  await expect(grid).toBeFocused();
  await release("coarse");
  await expect(panel).toHaveAttribute("data-raster-samples", "8");
  await expect(grid).toBeFocused();

  const overview = page.locator("#overview-toggle");
  await overview.click();
  await grid.focus();
  await expect(grid).toBeFocused();
  await release("fine");
  await expect(panel).toHaveAttribute("data-raster-samples", "64");
  await expect(page.locator("#minimap-title")).toHaveText(
    "Whole map · terrain",
  );
  await expect(grid).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(overview).toBeFocused();
  await expect(page.locator("#minimap-title")).toHaveText("Minimap · terrain");
});
