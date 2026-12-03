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
