import { expect, type Page } from "@playwright/test";
import { test as preferredTest } from "../../server.js";
import { PNG } from "pngjs";
import { gameAssets } from "../game-assets.js";
import { freshHud } from "../village/fixtures/resources.js";
import {
  fallbackTest,
  forceCanvas,
  forceWebGl,
} from "../rendering/backends.js";

/** Blue pixels around the screen's centre, where the primary unit stands. */
async function primaryBluePixels(page: Page, center: { x: number; y: number }) {
  const image = PNG.sync.read(
    await page.screenshot({
      clip: { x: center.x - 140, y: center.y - 140, width: 280, height: 280 },
    }),
  );
  let count = 0;
  for (let index = 0; index < image.data.length; index += 4) {
    const [r = 0, g = 0, b = 0] = image.data.subarray(index, index + 3);
    if (b > 150 && b > r + 30 && b > g + 30) count++;
  }
  return count;
}

/** The renderer in use and where it shows the player's Scout, in one read. */
async function primaryOnScreen(page: Page) {
  return page.evaluate(() => {
    const actors = JSON.parse(
      document.querySelector("#scene")?.getAttribute("data-actors") ?? "[]",
    ) as { kind: string; owned: boolean; x: number; y: number }[];
    return {
      renderer: document
        .querySelector("#playground")
        ?.getAttribute("data-renderer"),
      scout: actors.find((actor) => actor.owned && actor.kind === "Scout"),
    };
  });
}

for (const backend of ["preferred", "webgl2", "canvas"] as const) {
  const test = backend === "preferred" ? preferredTest : fallbackTest;
  test(`synthetic prepared forest serves metadata, draws and moves on ${backend}`, async ({
    page,
    request,
  }) => {
    expect((await request.post("/maps/reset")).status()).toBe(204);
    if (backend === "webgl2") await forceWebGl(page);
    if (backend === "canvas") await forceCanvas(page);
    await gameAssets(page);
    const errors: string[] = [];
    const fetched = new Set<string>();
    page.on("pageerror", (error) => errors.push(error.message));
    page.on("response", async (response) => {
      if (!response.url().includes("/chunks/") || !response.ok()) return;
      // Chromium drops the body of a chunk response caught by a navigation;
      // camera prefetch makes that more common. It says nothing about the forest.
      const body = await response.json().catch(() => null);
      if (body?.payload_hex?.startsWith("05") && fetched.size < 64)
        fetched.add(response.url());
    });
    await page.goto("/?play=1");
    await expect(page.locator("#connection")).toHaveText("connected", {
      timeout: 30_000,
    });
    await expect(page.locator("#playground")).toHaveAttribute(
      "data-assets",
      "aoe2-local",
    );
    const token = await page.evaluate(() =>
      localStorage.getItem("aoeworld.resume-token"),
    );
    if (!token) throw new Error("Connected controller token absent");
    expect(token).toMatch(/^[0-9a-f]{48}$/i);
    // Supplied only by the disposable canonical E2E stack. This is an immutable
    // synthetic prepared package, not a claim that fallback Paris is playable.
    const hash = process.env["AOE_E2E_LANDSCAPE_HASH"];
    if (!hash)
      throw new Error(
        "Run through make test-e2e to prepare the synthetic forest",
      );
    expect(hash).toMatch(/^[0-9a-f]{64}$/);
    const response = await request.post(`/maps/${hash}`, {
      headers: { "X-AoeWorld-Controller-Token": token },
    });
    expect(response.ok(), await response.text()).toBeTruthy();
    const activation = await response.json();
    expect(activation.start_available).toBeTruthy();
    expect(activation.content_hash).toBe(hash);
    const packageResponse = await request.get(`/maps/${hash}`);
    expect(packageResponse.ok()).toBeTruthy();
    const pkg = await packageResponse.json();
    expect(pkg.schema_version).toBe(2);
    // Larger fish stocks change package identity even on a dry map.
    expect(pkg.generation_recipe_version).toBe(5);
    expect(pkg.request).not.toHaveProperty("detail_profile");
    expect(pkg.estimate.tiles_per_side).toBe(512);
    // Prepared-page tile labels may say SourceDerived; these samples are
    // synthetic test inputs, not observed real geodata or source qualification.
    expect(pkg.source_locks).toEqual([]);
    expect(pkg.projection.horizontal_crs).toBe(
      "synthetic-test-only-constant-grid-v1",
    );
    expect(pkg.provenance).toEqual({
      elevation: "fallback",
      water: "fallback",
      vegetation: "fallback",
      historical_land_use: "fallback",
    });
    expect(pkg.environment.samples_per_axis).toBe(1);
    expect(pkg.environment.vegetation.levels).toHaveLength(1);
    const chunkResponse = await request.get(`/maps/${hash}/chunks/8/8`);
    expect(chunkResponse.ok()).toBeTruthy();
    expect((await chunkResponse.json()).payload_hex).toMatch(/^05/);
    // Activation retires the old world; the existing UI explicitly requires a
    // reconnect to join its replacement. Wait until reset cleared the old token.
    await expect(page.locator("#connection")).toHaveText(/reconnect/);
    await page.getByRole("button", { name: "Menu", exact: true }).click();
    await page.getByRole("button", { name: "Reconnect to server" }).click();
    await expect(page.locator("#connection")).toHaveText("connected");
    await expect
      .poll(() => [...fetched].some((url) => url.includes(hash)), {
        timeout: 30_000,
      })
      .toBeTruthy();
    // A frame of this forest can take a second in software, and every question
    // to the page waits for the frame being drawn. Locator actions and element
    // screenshots ask several, which used up the test's time. The keyboard and
    // the plain mouse act at once, so wait for the one HUD refresh that shows
    // the result. The canvas fills the viewport.
    const viewport = page.viewportSize();
    if (!viewport) throw new Error("Viewport missing");
    const center = { x: viewport.width / 2, y: viewport.height / 2 };
    let renderer: string | null | undefined;
    // Home shows the town until the Scout of the new world is known.
    await expect
      .poll(
        async () => {
          await page.keyboard.press("Home");
          await freshHud(page);
          const shown = await primaryOnScreen(page);
          renderer = shown.renderer;
          return shown.scout
            ? Math.hypot(shown.scout.x - center.x, shown.scout.y - center.y)
            : Infinity;
        },
        { timeout: 30_000 },
      )
      .toBeLessThan(1);
    if (backend !== "preferred")
      expect(renderer).toBe(backend === "canvas" ? "canvas2d" : backend);
    await expect
      .poll(() => primaryBluePixels(page, center), { timeout: 30_000 })
      .toBeGreaterThan(10);
    const point = async (x: number, y: number) => {
      await page.mouse.move(x, y);
      await freshHud(page);
    };
    await point(center.x, center.y);
    const inspection = page.locator("#tile-inspection");
    await expect(inspection).toContainText(/tile -?\d+, -?\d+:/);
    const tileAtCenter = async () =>
      (await inspection.textContent())?.match(/tile (-?\d+), (-?\d+)/)?.[0];
    const startTile = await tileAtCenter();
    expect(startTile).toBeDefined();
    await page.mouse.click(center.x, center.y);
    // Cross a real tile boundary at the ordinary zoom while staying within the
    // certified clear footprint. A 35px shift is still inside the starting tile.
    const destination = { x: center.x + 128, y: center.y };
    await point(destination.x, destination.y);
    await expect(inspection).toContainText("passable");
    await expect.poll(tileAtCenter).not.toBe(startTile);
    await page.mouse.click(destination.x, destination.y, {
      button: "right",
    });
    await point(center.x, center.y);
    // Recenter from authoritative unit state: sprite animation alone cannot
    // satisfy this assertion by moving blue pixels within a stationary tile.
    await expect
      .poll(
        async () => {
          await page.keyboard.press("Home");
          await freshHud(page);
          return (await tileAtCenter()) ?? startTile;
        },
        { timeout: 30_000 },
      )
      .not.toBe(startTile);
    expect(errors).toEqual([]);
  });
}
