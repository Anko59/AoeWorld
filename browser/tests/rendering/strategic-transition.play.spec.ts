import { mkdir, readFile, writeFile } from "node:fs/promises";
import { gameAssets } from "../game-assets.js";
import { forceWebGl } from "./backends.js";
import { expect } from "@playwright/test";
import { test } from "../../server.js";

test("a complete far surface replaces the live game and returns to a complete near frame", async ({
  page,
  request,
}) => {
  test.setTimeout(90_000);
  // Optional local original-art qualification uses the same assertions. Normal
  // regression runs use the disposable server and the standard art fixture.
  const config = await readFile(
    "../.cache/showcase/transition.json",
    "utf8",
  ).then(
    (text) => JSON.parse(text) as { url: string },
    () => null,
  );
  if (config) expect(config.url).toBe("http://127.0.0.1:8155/");
  else {
    expect(
      (await request.post("/maps/reset?scenario=feudal-military")).status(),
    ).toBe(204);
    await gameAssets(page);
  }
  await forceWebGl(page);
  await page.goto(
    `${config?.url ?? "/"}?play=1#x=128&y=122&zoom=.35&renderer=webgl2`,
  );
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 60_000,
  });
  await expect(page.locator("#scene")).toHaveCSS("opacity", "1");
  if (config) {
    await mkdir("../.cache/showcase/frames", { recursive: true });
    await page.screenshot({
      path: "../.cache/showcase/frames/direct-near-first.png",
    });
  }
  await page.evaluate(() => {
    location.hash = "x=128&y=122&zoom=.08";
  });
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
  await expect(page.locator("#scene")).toHaveCSS("opacity", "0");
  await expect(page.locator("#strategic-cockpit")).toBeVisible();
  const far = page.locator("#strategic-scene");
  await expect(far).toBeVisible();
  const box = await far.boundingBox();
  expect(box).toEqual({ x: 0, y: 0, width: 1280, height: 720 });
  if (config) {
    await page.screenshot({
      path: "../.cache/showcase/frames/direct-far-middle.png",
    });
    const state = await page.locator("#scene").evaluate((e) => ({
      ...e.dataset,
      opacity: getComputedStyle(e).opacity,
    }));
    await writeFile(
      "../.cache/showcase/direct-state.json",
      JSON.stringify({ state, box }, null, 2),
    );
  }
  await page.evaluate(() => {
    location.hash = "x=128&y=122&zoom=.35";
  });
  await expect(far).toBeHidden();
  await expect(page.locator("#scene")).toHaveCSS("opacity", "1");
  if (config) {
    await page.screenshot({
      path: "../.cache/showcase/frames/direct-near-last.png",
    });
    const png = await page
      .locator("#scene")
      .evaluate(
        (e) =>
          (e as HTMLCanvasElement).toDataURL("image/png").split(",")[1] ?? "",
      );
    await writeFile(
      "../.cache/showcase/frames/near-canvas.png",
      Buffer.from(png, "base64"),
    );
  }
});

test("cached strategic frames remain painted between redraws", async ({
  page,
  request,
}) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  await forceWebGl(page);
  await page.goto("/?play=1#x=128&y=128&zoom=.04&renderer=webgl2");
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-view-painted",
    "true",
  );
  const cached = await page.evaluate(async () => {
    const scene = document.getElementById("scene");
    const far = document.getElementById("strategic-scene");
    if (!scene || !far) throw new Error("Scene missing");
    let previous = far.dataset.redraws;
    const painted: string[] = [];
    for (let frame = 0; frame < 24; frame++) {
      await new Promise(requestAnimationFrame);
      const next = far.dataset.redraws;
      if (next === previous)
        painted.push(scene.dataset.viewPainted ?? "missing");
      previous = next;
    }
    return painted;
  });
  expect(cached.length).toBeGreaterThan(0);
  expect(cached.every((value) => value === "true")).toBe(true);
});

test("the ground follows the close camera while streamed chunks are withheld", async ({
  page,
  request,
}) => {
  test.setTimeout(90_000);
  const hash = process.env["AOE_E2E_LANDSCAPE_HASH"];
  if (!hash) throw new Error("The E2E stack must supply a prepared map");
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
  await forceWebGl(page);
  await page.goto("/?play=1#x=256&y=256&zoom=.04");
  await expect(page.locator("#connection")).toHaveText("connected");
  await page.evaluate(async (hash) => {
    const response = await fetch(`/maps/${hash}`, {
      method: "POST",
      headers: {
        "x-aoeworld-controller-token":
          localStorage.getItem("aoeworld.resume-token") ?? "",
      },
    });
    if (!response.ok) throw new Error(await response.text());
  }, hash);
  await expect(page.locator("#connection")).toHaveText(/reconnect/);
  await page.getByRole("button", { name: "Menu", exact: true }).click();
  await page.getByRole("button", { name: "Reconnect to server" }).click();
  await expect(page.locator("#minimap")).toHaveAttribute("data-map-hash", hash);
  const far = page.locator("#strategic-scene");
  const scene = page.locator("#scene");
  await expect(far).toHaveAttribute("data-terrain-draws", "1");

  let releaseChunks: () => void = () => {};
  const chunkBarrier = new Promise<void>((resolve) => {
    releaseChunks = resolve;
  });
  let requested = 0;
  await page.route(`**/maps/${hash}/chunks/*/*`, async (route) => {
    requested++;
    await chunkBarrier;
    await route.continue().catch(() => {});
  });
  try {
    await page.evaluate(() => {
      location.hash = "x=256&y=256&zoom=.35";
    });
    await expect.poll(() => requested).toBeGreaterThan(0);
    await expect(scene).toHaveAttribute("data-lod", "sprites");
    await expect(scene).toHaveAttribute("data-view-painted", "false");
    await expect(far).toHaveAttribute("data-detail-preview", "true");
    await expect(far).toHaveAttribute("data-terrain-draws", "1");
    await expect(scene).toHaveCSS("opacity", "0");
    const drawn = await far.getAttribute("data-redraws");
    await page.mouse.move(600, 300);
    await page.mouse.down({ button: "middle" });
    await page.mouse.move(680, 300);
    await page.mouse.up({ button: "middle" });
    await expect(page.locator("#minimap")).not.toHaveAttribute(
      "data-camera-x",
      "256",
    );
    await expect(far).not.toHaveAttribute("data-redraws", drawn ?? "");
    await expect(far).toHaveAttribute("data-detail-preview", "true");
    await expect(far).toBeVisible();
  } finally {
    releaseChunks();
  }
  await expect(scene).toHaveAttribute("data-view-painted", "true", {
    timeout: 45_000,
  });
  await expect(far).toBeHidden();
  await expect(scene).toHaveCSS("opacity", "1");
});
