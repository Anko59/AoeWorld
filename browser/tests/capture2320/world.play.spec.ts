import { readLayout, type Frame } from "./layout.js";
import { existsSync, readdirSync } from "node:fs";
import { expect } from "@playwright/test";
import { fallbackTest as test, forceWebGl } from "../rendering/backends.js";
import { gameAssets } from "../game-assets.js";
import { spawn } from "node:child_process";
import { createServer } from "node:net";
test("world10 captures", async ({ page }) => {
  const saves = "../.cache/2320/saves";
  test.skip(
    !existsSync(saves) ||
      !readdirSync(saves).some((name) => name.endsWith("-world10.save")),
    "Requires the private world10 save and matching map in .cache/2320",
  );
  test.setTimeout(780000);
  const server = createServer();
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  const bind = "127.0.0.1:" + (server.address() as { port: number }).port;
  await new Promise<void>((resolve) => server.close(() => resolve()));
  const child = spawn("target/release/aoe-server", [], {
    cwd: "..",
    env: {
      ...process.env,
      AOE_SCENARIO: "smoke",
      AOE_BIND: bind,
      AOE_AI_RUNTIME: "rust",
      AOE_MAP_PACKAGE_DIRECTORY: ".cache/2320",
    },
  });
  child.stdout.resume();
  child.stderr.on("data", (b) => console.log(String(b).slice(-200)));
  try {
    const url = "http://" + bind + "/";
    await expect
      .poll(
        async () =>
          fetch(url)
            .then((r) => r.status)
            .catch(() => 0),
        { timeout: 30000 },
      )
      .toBe(200);
    await forceWebGl(page);
    await gameAssets(page, true);
    await page.setViewportSize({ width: 1920, height: 1080 });
    page.on("pageerror", (e) => console.log(e.message));
    page.on("response", (r) => {
      if (r.status() >= 400 && r.url().includes("skirmish"))
        console.log(r.url(), r.status(), r.statusText());
    });
    await page.goto(url);
    await page.getByRole("button", { name: "Load Game" }).click();
    await page
      .getByRole("button", { name: "Resume world10" })
      .click({ timeout: 60000 });
    await expect(
      page.locator("#loading-error:visible, #start-sequence[hidden]"),
    ).not.toHaveCount(0, { timeout: 660000 });
    if (await page.locator("#loading-error").isVisible())
      throw Error(await page.locator("#loading-error").innerText());
    await expect(page.locator("#start-sequence")).toBeHidden({
      timeout: 10000,
    });
    await expect(page.locator("#connection")).toHaveText("connected");
    const camera = page.locator("#minimap");
    await expect(camera).toHaveAttribute("data-camera-x", /[0-9]/);
    const x = await camera.getAttribute("data-camera-x"),
      y = await camera.getAttribute("data-camera-y");
    console.log({ x, y });
    await page.evaluate(
      ({ x, y }) => {
        location.hash = "x=" + x + "&y=" + y + "&zoom=.006";
      },
      { x, y },
    );
    await expect(page.locator("#strategic-scene")).toBeVisible({
      timeout: 30000,
    });
    await page.waitForFunction(
      () =>
        Number(
          document.querySelector<HTMLElement>("#strategic-scene")?.dataset
            .holdingRuns,
        ) > 0,
    );
    await expect(page.locator("#minimap-map")).toHaveAttribute(
      "data-fog",
      "enabled",
    );
    await expect(page.locator("#cockpit-reveal")).toBeHidden({
      timeout: 20000,
    });
    for (const width of [1920, 2560]) {
      await page.setViewportSize({ width, height: (width * 9) / 16 });
      await page.waitForFunction(
        () =>
          document.querySelector<HTMLCanvasElement>("#strategic-scene")
            ?.clientWidth === innerWidth,
      );
      for (const zoom of [0.003, 0.012, 0.006]) {
        await page.evaluate(
          ({ x, y, zoom }) => {
            location.hash = "x=" + x + "&y=" + y + "&zoom=" + zoom;
          },
          { x, y, zoom },
        );
        await page.waitForFunction(
          ({ zoom, width }) => {
            const frame =
              document.querySelector<Frame>("#strategic-scene")?.symbolLayout;
            return (
              frame &&
              Math.abs(frame.zoom - zoom) < 0.00001 &&
              Math.abs(frame.width - width) < 1 &&
              frame.boxes.length > 0
            );
          },
          { zoom, width },
          { timeout: 60000 },
        );
        const result = await readLayout(page);
        expect.soft(result.failed).toBe(0);
        console.log("MEASURE", JSON.stringify({ zoom, ...result }));
        expect.soft(result.total, JSON.stringify(result)).toBe(0);
        expect(result.kinds.army).toBeGreaterThan(0);
        expect(result.kinds.building).toBeGreaterThan(0);
        expect(result.visible).toBeGreaterThan(0);
        if (zoom === 0.006)
          expect(result.reports).toBeGreaterThan(result.visible);
        await page.screenshot({
          path: `../reports/e2e/2320-after-world10-${width}-${zoom}.png`,
        });
      }
      await page.screenshot({
        path: `../reports/e2e/2320-after-world10-${width}.png`,
      });
      for (const open of [false, true]) {
        const panel = page.locator("#scoreboard");
        if (
          (await panel.evaluate((el) => (el as HTMLDetailsElement).open)) !==
          open
        )
          await panel.locator("summary").click();
        const collisions = () =>
          panel.evaluate((el) => {
            const box = el.getBoundingClientRect();
            return [
              ...document.querySelectorAll("button,[role=button],summary"),
            ]
              .filter((b) => {
                const r = b.getBoundingClientRect();
                return (
                  !el.contains(b) &&
                  b.checkVisibility({
                    checkVisibilityCSS: true,
                    checkOpacity: true,
                  }) &&
                  r.width &&
                  r.height &&
                  r.right > box.left &&
                  r.left < box.right &&
                  r.bottom > box.top &&
                  r.top < box.bottom
                );
              })
              .map(
                (b) => b.id || b.getAttribute("aria-label") || b.textContent,
              );
          });
        await expect.soft.poll(collisions, { timeout: 15000 }).toEqual([]);
        console.log({ width, open, hits: await collisions() });
        if (open)
          await page.screenshot({
            path: `../reports/e2e/2320-after-world10-scores-${width}.png`,
          });
      }
      await page.locator("#scoreboard summary").click();
      const filters = [
        "armies",
        "economy",
        "buildings",
        "resources",
        "roads",
        "threats",
      ];
      for (const k of filters)
        await page.locator(`[data-layer="${k}"]`).click();
      await page.screenshot({
        path: `../reports/e2e/2320-after-world10-land-${width}.png`,
      });
      for (const k of filters)
        await page.locator(`[data-layer="${k}"]`).click();
    }
  } finally {
    child.kill("SIGKILL");
  }
});
