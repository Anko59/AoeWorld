import { mkdir, readFile, writeFile } from "node:fs/promises";
import { gameAssets } from "../game-assets.js";
import { forceWebGl } from "./backends.js";
import {
  expect,
  type APIRequestContext,
  type Locator,
  type Page,
} from "@playwright/test";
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

async function openLandscapeOverview(page: Page, request: APIRequestContext) {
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
  await expect(page.locator("#strategic-scene")).toHaveAttribute(
    "data-terrain-draws",
    "1",
  );
  return hash;
}

async function selectScout(page: Page, scene: Locator) {
  const findScout = async () =>
    (
      JSON.parse((await scene.getAttribute("data-actors")) ?? "[]") as {
        kind: string;
        x: number;
        y: number;
      }[]
    ).find((actor) => actor.kind.startsWith("Scout"));
  await expect.poll(findScout).toBeDefined();
  const scout = await findScout();
  if (!scout) throw new Error("Scout missing from the detailed frame");
  await page.mouse.click(scout.x, scout.y);
  await expect(page.locator("#selection-name")).toContainText("Scout");
}

function moveOrders(page: Page) {
  let moves = 0;
  page.on("websocket", (socket) => {
    socket.on("framesent", ({ payload }) => {
      if (typeof payload !== "string" && payload[0] === 2) moves++;
    });
  });
  return () => moves;
}

test("the ground follows the close camera while streamed chunks are withheld", async ({
  page,
  request,
}) => {
  test.setTimeout(90_000);
  const hash = await openLandscapeOverview(page, request);
  const far = page.locator("#strategic-scene");
  const scene = page.locator("#scene");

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

test("a failed visible chunk allows detailed rendering, picking and orders", async ({
  page,
  request,
}) => {
  test.setTimeout(90_000);
  const moves = moveOrders(page);
  const hash = await openLandscapeOverview(page, request);
  await page.route(`**/maps/${hash}/chunks/7/8`, (route) =>
    route.fulfill({ status: 503 }),
  );
  await page.evaluate(() => {
    location.hash = "x=256&y=256&zoom=.35";
  });
  const scene = page.locator("#scene");
  await expect(scene).toHaveAttribute("data-chunks-failed", "1");
  await expect(scene).toHaveAttribute("data-chunks-pending", "0");
  await expect(scene).toHaveAttribute("data-view-painted", "true");
  await expect(page.locator("#strategic-scene")).toBeHidden();

  await selectScout(page, scene);
  await page.mouse.click(700, 360, { button: "right" });
  await expect.poll(moves).toBeGreaterThan(0);
});

test("detailed ground accepts orders while neighboring terrain streams", async ({
  page,
  request,
}) => {
  test.setTimeout(90_000);
  const moves = moveOrders(page);
  const hash = await openLandscapeOverview(page, request);
  const scene = page.locator("#scene");
  const far = page.locator("#strategic-scene");
  await page.evaluate(() => {
    location.hash = "x=256&y=256&zoom=.85";
  });
  await expect(scene).toHaveAttribute("data-lod", "sprites");
  await expect(scene).toHaveAttribute("data-chunks-pending", "0");
  await expect(far).toBeHidden();

  let releaseChunks: () => void = () => {};
  const chunkBarrier = new Promise<void>((resolve) => {
    releaseChunks = resolve;
  });
  await page.route(`**/maps/${hash}/chunks/**`, async (route) => {
    await chunkBarrier;
    await route.continue().catch(() => {});
  });
  try {
    await page.evaluate(() => {
      location.hash = "x=256&y=256&zoom=.12";
    });
    await expect(page.locator("#minimap")).toHaveAttribute("data-zoom", "0.12");
    await expect(scene).not.toHaveAttribute("data-chunks-pending", "0");
    await expect(scene).toHaveAttribute("data-view-painted", "true");
    await expect(far).toBeHidden();
    await selectScout(page, scene);
    await page.mouse.click(700, 360, { button: "right" });
    await expect.poll(moves).toBeGreaterThan(0);
  } finally {
    releaseChunks();
  }
});
