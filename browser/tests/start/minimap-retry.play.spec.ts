import { expect } from "@playwright/test";
import { test } from "../../server.js";

test("far view waits for the fine terrain when a reload has only coarse water", async ({
  page,
}) => {
  await page.route("**/start/bootstrap.js", (route) =>
    route.fulfill({
      contentType: "application/javascript",
      body: `
        import { initInterface } from '/interface/hud.js';
        import { initNavigation } from '/navigation.js';
        initInterface(); initNavigation();
      `,
    }),
  );
  const raster = (axis: number, kind: number) => {
    const bytes = Buffer.alloc(8 + axis * axis, 128 | kind);
    bytes.write("AWMM");
    bytes.writeUInt16LE(axis, 4);
    bytes.writeUInt16LE(0, 6);
    return { contentType: "application/octet-stream", body: bytes };
  };
  const hash = "b".repeat(64);
  await page.route(`**/maps/${hash}/minimap/coarse`, (route) =>
    route.fulfill(raster(64, 11)),
  );
  let releaseFine: () => void = () => {};
  const fine = new Promise<void>((resolve) => (releaseFine = resolve));
  await page.route(`**/maps/${hash}/minimap`, async (route) => {
    await fine;
    await route.fulfill(raster(512, 0));
  });
  await page.goto("/?play=1");
  await page.reload();
  await page.evaluate(() => {
    const nav = Reflect.get(window, "aoeNavigation");
    nav.present(
      new Float64Array([
        5000, 5000, 2500, 2500, 2500, 2500, 600, 400, 0.06, 1, 0,
      ]),
    );
    void nav.map(new Uint8Array(32).fill(187));
  });
  const sample = () =>
    page.evaluate(() => {
      const nav = Reflect.get(window, "aoeNavigation");
      nav.fog(true, []);
      nav.strategic.frame([5000, 5000, 2500, 2500, 600, 400, 0.06, 1]);
      const canvas =
        document.querySelector<HTMLCanvasElement>("#strategic-scene");
      const context = canvas?.getContext("2d");
      if (!context || !canvas) throw new Error("Strategic canvas missing");
      return {
        draws: canvas.dataset.terrainDraws,
        pixel: [...context.getImageData(300, 200, 1, 1).data],
      };
    });
  const minimap = page.locator("#minimap");
  try {
    await expect(minimap).toHaveAttribute("data-raster", "coarse");
    const pending = await sample();
    expect(pending.draws).toBe("0");
    expect(pending.pixel).not.toEqual([113, 132, 147, 255]);
  } finally {
    releaseFine();
  }
  await expect(minimap).toHaveAttribute("data-raster", "ready");
  expect(await sample()).toEqual({ draws: "1", pixel: [171, 178, 155, 255] });
});

for (const resumed of [false, true]) {
  for (const unavailable of ["pending", "503", "404"]) {
    test(`${resumed ? "resumed" : "new"} match is playable while its minimap is ${unavailable}`, async ({
      page,
    }) => {
      await page.route("**/start/bootstrap.js", (route) =>
        route.fulfill({
          contentType: "application/javascript",
          body: `
          import { initInterface } from '/interface/hud.js';
          import { initNavigation } from '/navigation.js';
          import { initStartSequence } from '/start/sequence.js';
          initInterface(); initNavigation();
          window.aoeStart = initStartSequence({ readJson: r => r.json(), start() {}, cancel() {} });
        `,
        }),
      );
      if (resumed)
        await page.addInitScript(() =>
          localStorage.setItem("aoeworld.resume-token", "a".repeat(48)),
        );
      let requests = 0;
      await page.route("**/maps/*/minimap", (route) => {
        requests++;
        if (requests === 1) {
          if (unavailable === "pending") return;
          return route.fulfill({ status: Number(unavailable) });
        }
        return route.fulfill({
          contentType: "application/octet-stream",
          body: Buffer.from([65, 87, 77, 77, 2, 0, 0, 0, 0, 0, 0, 0]),
        });
      });
      await page.clock.install();
      await page.goto("/?skipIntro=1");
      if (!resumed)
        await page
          .getByRole("button", { name: "Single Player", exact: true })
          .click();
      await page.evaluate((resumed) => {
        const start = Reflect.get(window, "aoeStart");
        const nav = Reflect.get(window, "aoeNavigation");
        const scene = document.getElementById("scene");
        const connection = document.getElementById("connection");
        if (!scene || !connection) throw new Error("scene UI missing");
        scene.dataset["frame"] = "1";
        scene.dataset["viewPainted"] = "true";
        scene.dataset["chunksPending"] = scene.dataset["chunksFailed"] = "0";
        connection.textContent = "connected";
        if (resumed)
          start.resume({ phase: "ready", content_hash: "b".repeat(64) });
        else {
          start.begin();
          start.activated({
            start_available: true,
            content_hash: "b".repeat(64),
          });
        }
        // The renderer publishes markers after applying input and drawing.
        // frame() only consumes navigation input since the canvas sync split.
        nav.present(
          new Float64Array([256, 256, 64, 64, 64, 64, 1200, 800, 1, 0, 1]),
        );
        void nav.map(new Uint8Array(32).fill(187));
        scene.dataset["frame"] = "2";
      }, resumed);
      await expect.poll(() => requests).toBe(1);
      await page.clock.fastForward(1000);
      await expect(page.locator("#start-sequence")).toBeHidden({
        timeout: 1000,
      });
      await expect(page.locator("body")).toHaveAttribute(
        "data-start-state",
        "game",
      );
      if (unavailable === "pending") {
        await page.clock.fastForward(44_001);
        await expect(page.locator("#minimap")).toHaveAttribute(
          "data-raster",
          "failed",
        );
      }
      await page.clock.fastForward(5000);
      await expect.poll(() => requests).toBe(2);
      await expect(page.locator("#minimap")).toHaveAttribute(
        "data-raster",
        "ready",
      );
      await page.clock.fastForward(1000);
      await expect(page.locator("#start-sequence")).toBeHidden();
      await expect(page.locator("body")).toHaveAttribute(
        "data-start-state",
        "game",
      );
    });
  }
}
