import { expect, type BrowserContext, type Page } from "@playwright/test";
import { isolatedTest } from "../../server.js";
import { PNG } from "pngjs";
import { gameAssets } from "../game-assets.js";

// Keep both seats connected until the final raster check. Close the extra
// context in fixture teardown, where Playwright also closes the first one.
const test = isolatedTest.extend<{ secondContext: BrowserContext }>({
  secondContext: async ({ browser }, use) => {
    const context = await browser.newContext();
    try {
      await use(context);
    } finally {
      await context.close();
    }
  },
});

test.use({ video: { mode: "on", size: { width: 1280, height: 720 } } });

async function camera(page: Page, x: string, y: string, zoom: string) {
  await expect(page.locator("#minimap")).toHaveAttribute("data-camera-x", x);
  await expect(page.locator("#minimap")).toHaveAttribute("data-camera-y", y);
  await expect(page.locator("#minimap")).toHaveAttribute("data-zoom", zoom);
}

test("a second page's camera fragments settle on terrain the first page opened and pan without history writes", async ({
  page,
  secondContext,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page, true);
  await page.goto("/?play=1");
  await expect(page.locator("#connection")).toHaveText("connected");
  const token = await page.evaluate(() =>
    localStorage.getItem("aoeworld.resume-token"),
  );
  expect(token).toBeTruthy();
  const hash = process.env["AOE_E2E_LANDSCAPE_HASH"];
  if (!hash)
    throw new Error("The disposable E2E stack supplies a prepared map");
  const activation = await page.evaluate(async (hash) => {
    const response = await fetch(`/maps/${hash}`, {
      method: "POST",
      headers: {
        "x-aoeworld-controller-token":
          localStorage.getItem("aoeworld.resume-token") ?? "",
      },
    });
    if (!response.ok) throw new Error(await response.text());
    return response.json() as Promise<{
      content_hash: string;
      start_available: boolean;
    }>;
  }, hash);
  expect(activation.start_available).toBe(true);
  await expect(page.locator("#connection")).toHaveText(/reconnect/);
  await page.getByRole("button", { name: "Menu", exact: true }).click();
  await page.getByRole("button", { name: "Reconnect to server" }).click();
  await expect
    .poll(() =>
      page.evaluate(() => localStorage.getItem("aoeworld.resume-token")),
    )
    .not.toBe(token);
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect
    .poll(() =>
      page.evaluate(() => localStorage.getItem("aoeworld.resume-token")),
    )
    .toBeTruthy();
  // A connected socket can still be receiving the replacement world. Let its
  // terrain and WebGPU presentation settle before another renderer competes
  // for the same browser worker.
  await expect(page.locator("#minimap")).toHaveAttribute(
    "data-map-hash",
    activation.content_hash,
  );
  await expect(page.locator("#minimap")).toHaveAttribute(
    "data-raster",
    "ready",
  );
  await expect(
    page.locator('#scene[data-chunks-pending="0"][data-chunks-failed="0"]'),
  ).toHaveAttribute("data-view-painted", "true");
  // The first page opens on its town, wherever the map's start rule puts it. The
  // second page looks at the clear ground beside that town: a fixed spot falls
  // under the fog as soon as the start moves, and so does more ground around it
  // at a wider zoom. The world is 512 tiles wide; the map played before it is
  // centred beyond that.
  const minimap = page.locator("#minimap");
  await expect(minimap).toHaveAttribute("data-camera-x", /^\d{1,3}(\.\d+)?$/);
  const town = {
    x: Number(await minimap.getAttribute("data-camera-x")),
    y: Number(await minimap.getAttribute("data-camera-y")),
  };
  const beside = { x: String(town.x + 3.25), y: String(town.y - 1.75) };
  await test.step("Join the same map from a separate seat", async () => {
    const second = await secondContext.newPage();
    await gameAssets(second, true);
    const url = new URL(
      `/#x=${beside.x}&y=${beside.y}&zoom=2.5&renderer=canvas`,
      page.url(),
    ).href;
    await second.goto(url);
    await expect(second.locator("#connection")).toHaveText("connected");
    await expect(second.locator("#minimap")).toHaveAttribute(
      "data-map-hash",
      activation.content_hash,
    );
    await expect(second.locator("#playground")).toHaveAttribute(
      "data-renderer",
      "canvas2d",
    );
    await camera(second, beside.x, beside.y, "2.5");
    // The canvas can still show an earlier frame after the chunks are resident.
    await expect(
      second.locator('#scene[data-chunks-pending="0"][data-chunks-failed="0"]'),
    ).toHaveAttribute("data-view-painted", "true");
    // The far landscape no longer lies over the detailed canvas.
    await expect(second.locator("#strategic-scene")).toBeHidden();
    const scene = second.locator("#scene");
    await expect(scene).toHaveCSS("opacity", "1");
    // Sample the clear terrain to the right of the town. Keep the area and the
    // floor, so that neither blank background, fog nor the opaque tree fixtures
    // can satisfy this check.
    // Read the canvas itself: a screenshot waits for several composited frames,
    // over a second each while two software-drawn pages share a CI machine.
    // Once in 30 repeats a single reading held 961 points while the screenshot right
    // after it was all clear ground: read again until one reading holds enough.
    await expect(async () => {
      const samples = await scene.evaluate((element) => {
        const canvas = element as HTMLCanvasElement;
        const context = canvas.getContext("2d");
        if (!context) throw new Error("The scene is not drawn by Canvas 2D");
        const box = canvas.getBoundingClientRect();
        if (box.width !== canvas.width || box.height !== canvas.height)
          throw new Error("Canvas pixels are not page pixels");
        const [left, top, width, height] = [750, 150, 400, 300];
        const { data } = context.getImageData(left, top, width, height);
        const found: string[] = [];
        for (let y = 0; y < height; y += 10)
          for (let x = 0; x < width; x += 10) {
            // Ground under a panel is not on screen.
            const shown = document.elementFromPoint(
              box.left + left + x,
              box.top + top + y,
            );
            if (shown !== canvas) continue;
            const offset = (y * width + x) * 4;
            found.push(
              Array.from(data.subarray(offset, offset + 4), (value) =>
                value.toString(16).padStart(2, "0"),
              ).join(""),
            );
          }
        return found;
      });
      // Current composed grass base/accent for the flat temperate package,
      // including its geographic appearance tint; exclude the blue horse.
      const grass = samples.filter((color) =>
        ["457835ff", "2a5225ff"].includes(color),
      );
      expect(new Set(grass)).toEqual(new Set(["457835ff", "2a5225ff"]));
      expect(grass.length).toBeGreaterThan(1000);
    }).toPass({ timeout: 20_000, intervals: [250, 500, 1_000] });
    await expect(second.locator("#terrain-cache")).toHaveText(
      /\([1-9]\d* \/ 512 chunks\)/,
    );
    const frame = Number(
      await second.locator("#scene").getAttribute("data-frame"),
    );
    await second.evaluate(() => {
      location.hash = "x=300.5&y=280.25&zoom=2&renderer=webgpu";
    });
    await camera(second, "300.5", "280.25", "2");
    await expect(second.locator("#playground")).toHaveAttribute(
      "data-renderer",
      "canvas2d",
    );
    await expect(second.locator("#scene")).toHaveAttribute(
      "data-chunks-pending",
      "0",
    );
    await expect
      .poll(async () =>
        Number(await second.locator("#scene").getAttribute("data-frame")),
      )
      .toBeGreaterThan(frame);
    await second.evaluate(() => {
      location.hash = "x=bad&y=290.5&zoom=NaN";
    });
    await camera(second, "300.5", "290.5", "2");
    await second.mouse.move(600, 300);
    await second.keyboard.press("ArrowRight");
    await expect
      .poll(async () =>
        Number(await second.locator("#minimap").getAttribute("data-camera-x")),
      )
      .toBeGreaterThan(300.5);
    expect(new URL(second.url()).hash).toBe("#x=bad&y=290.5&zoom=NaN");
    await expect(second.locator("#scene")).toHaveAttribute(
      "data-chunks-pending",
      "0",
    );
    // The second page is seated too and holds its own token; a request without
    // any token is still refused, and its map raster comes from the opened package.
    expect(
      await second.evaluate(() =>
        localStorage.getItem("aoeworld.resume-token"),
      ),
    ).toMatch(/^[0-9a-f]{48}$/i);
    expect(
      await second.evaluate(
        async (hash) =>
          (await fetch(`/maps/${hash}`, { method: "POST" })).status,
        hash,
      ),
    ).toBe(403);
    // The terrain raster is decoded off the frame, into a blob URL.
    await expect(second.locator("#minimap-terrain")).toHaveAttribute(
      "href",
      /^(?:blob:|data:image)/,
    );
  });
});

test.describe("free map-edge camera", () => {
  test("outside centres stay fixed across zooms and stationary edge frames are measured", async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { fiveVillagerFixture } =
      await import("../village/fixtures/village.js");
    const { writeFile } = await import("node:fs/promises");
    await page.setViewportSize({ width: 1280, height: 720 });
    await gameAssets(page, true);
    await fiveVillagerFixture(page);
    await page.goto("/?play=1#x=-2&y=2&zoom=.5");
    await expect(page.locator("#connection")).toHaveText("connected");
    const measurements = [];
    for (const zoom of [0.25, 0.5, 1, 2]) {
      await page.evaluate((zoom) => {
        location.hash = `x=-2&y=2&zoom=${zoom}`;
      }, zoom);
      await camera(page, "-2", "2", String(zoom));
      await expect(page.locator("#scene")).toHaveAttribute(
        "data-chunks-pending",
        "0",
        { timeout: 60_000 },
      );
      await page.waitForTimeout(500);
      const clip = { x: 20, y: 80, width: 1000, height: 400 };
      const first = PNG.sync.read(
        await page.screenshot({
          clip,
          path: `../.cache/showcase/camera-${zoom}-first.png`,
        }),
      );
      await page.waitForTimeout(500);
      const last = PNG.sync.read(
        await page.screenshot({
          clip,
          path: `../.cache/showcase/camera-${zoom}-last.png`,
        }),
      );
      let changedPixels = 0;
      for (let i = 0; i < first.data.length; i += 4) {
        if (
          first.data
            .subarray(i, i + 4)
            .compare(last.data.subarray(i, i + 4)) !== 0
        )
          changedPixels++;
      }
      await camera(page, "-2", "2", String(zoom));
      measurements.push({
        zoom,
        changedPixels,
        pixels: first.width * first.height,
      });
    }
    await writeFile(
      "../.cache/showcase/camera-flicker.json",
      JSON.stringify(measurements, null, 2),
    );
    const video = page.video();
    await page.close();
    await video?.saveAs("../.cache/showcase/free-camera-raw.webm");
  });
});
