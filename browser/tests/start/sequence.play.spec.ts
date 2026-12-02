import { expect, type Page, type Route } from "@playwright/test";
import { test } from "../../server.js";
import { gameAssets } from "../game-assets.js";

test.beforeEach(async ({ page, request }) => {
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page);
});

test("the direct-game flag preserves terrain and capture hooks", async ({
  page,
}) => {
  await page.goto("/?play=1#x=100&y=100&zoom=1");
  await expect(page.locator("#scene")).toBeVisible();
  await expect(page.locator("#connection")).toHaveText("connected");
  const hash = process.env["AOE_E2E_LANDSCAPE_HASH"];
  if (!hash) throw new Error("The E2E stack must supply a prepared map");
  await page.evaluate(async (hash) => {
    const response = await fetch(`/maps/${hash}`, {
      method: "POST",
      headers: {
        "X-AoeWorld-Controller-Token":
          localStorage.getItem("aoeworld.resume-token") ?? "",
      },
    });
    if (!response.ok) throw new Error(await response.text());
  }, hash);
  await expect(page.locator("#connection")).toHaveText(/reconnect/);
  await page.getByRole("button", { name: "Menu", exact: true }).click();
  await page.getByRole("button", { name: "Reconnect to server" }).click();
  await expect(page.locator("#minimap")).toHaveAttribute("data-map-hash", hash);
  await page.evaluate(() => {
    location.hash = "x=100&y=101&zoom=1";
  });
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-chunks-pending",
    "0",
  );
  await expect(page.locator("#minimap")).toHaveAttribute(
    "data-raster",
    "ready",
  );
  await expect(page.locator("#minimap")).toHaveAttribute(
    "data-camera-x",
    "100",
  );
});

async function setup(page: Page) {
  await page.goto("/?skipIntro=1");
  await page
    .getByRole("button", { name: "Single Player", exact: true })
    .click();
  await expect(page.getByRole("heading", { name: "Game Setup" })).toBeVisible();
  await expect(page.locator("#connection")).toHaveText("connected");
}

test("a click skips the intro and the URL flag opens the menu immediately", async ({
  page,
}) => {
  await page.goto("/?introStills=1");
  await page.locator("#entry-intro").click();
  await expect(page.locator("#main-menu")).toBeVisible();
  await page.evaluate(() => sessionStorage.clear());
  await page.goto("/?skipIntro=1");
  await expect(page.locator("#main-menu")).toBeVisible();
  await expect(page.locator("#entry-intro")).toBeHidden();
});

test("single player opens skirmish with eight accessible player colours", async ({
  page,
}) => {
  await setup(page);
  const colours = page.getByRole("radiogroup", { name: "Player colour" });
  await expect(colours.getByRole("radio")).toHaveCount(8);
  await colours.getByRole("radio", { name: "Purple", exact: true }).check();
  await expect(
    colours.getByRole("radio", { name: "Purple", exact: true }),
  ).toBeChecked();
  await page.reload();
  await page
    .getByRole("button", { name: "Single Player", exact: true })
    .click();
  await expect(
    colours.getByRole("radio", { name: "Purple", exact: true }),
  ).toBeChecked();
  await page.getByRole("button", { name: "Back to menu" }).click();
  for (const name of ["Settings", "Multiplayer", "Campaign"]) {
    await expect(
      page.getByRole("button", { name: new RegExp(name) }),
    ).toBeDisabled();
  }
});

test("a preset submits the creator request and loading waits for visible terrain", async ({
  page,
}) => {
  await setup(page);
  await page.getByRole("radio", { name: "Orange", exact: true }).check();
  await page.getByRole("button", { name: "Alps", exact: true }).click();
  await expect(page.getByLabel("Starting latitude")).toHaveValue("46.6");
  await expect(page.getByLabel("Starting longitude")).toHaveValue("10.5");
  let original: Record<string, unknown> = {};
  let completed = false;
  let pages = 4;
  await page.route("**/maps/jobs", async (route) => {
    if (route.request().method() === "GET") return route.fulfill({ json: [] });
    original = route.request().postDataJSON();
    expect(route.request().headers()["idempotency-key"]).toMatch(
      /^[0-9a-f]{32}$/,
    );
    await route.fulfill({ json: { id: 91 } });
  });
  const hash = process.env["AOE_E2E_LANDSCAPE_HASH"];
  if (!hash) throw new Error("The E2E stack must supply a prepared map");
  let rasterRoute: Route | undefined;
  await page.route(`**/maps/${hash}/minimap`, (route) => {
    rasterRoute = route;
  });
  const terrainRoutes: Route[] = [];
  let releaseTerrain = false;
  await page.route(`**/maps/${hash}/chunks/*/*`, (route) => {
    if (releaseTerrain) return route.continue();
    terrainRoutes.push(route);
  });
  await page.route("**/maps/jobs/91", async (route) => {
    await route.fulfill({
      json: {
        id: 91,
        request: original,
        state: completed ? "completed" : "running",
        content_hash: hash,
        stage: "preparing_source",
        preparation: {
          mode: "overview",
          explanation: "Preparing the landscape",
        },
        progress: {
          phase: "building_pyramids",
          completed: pages,
          total: 16,
          unit: "pages",
        },
      },
    });
  });
  await page.getByRole("button", { name: "Start Game", exact: true }).click();
  await expect(page.locator("#loading-screen")).toBeVisible();
  await expect(page.locator("#loading-phase")).toContainText("4 / 16 pages");
  // One monotonic 0-100 bar over the whole creation, never the phase's own count.
  await expect(page.getByRole("progressbar")).toHaveAttribute(
    "aria-valuemax",
    "100",
  );
  await expect(page.locator("#loading-estimate")).toContainText("Estimating");
  pages = 8;
  await expect(page.locator("#loading-estimate")).toContainText(
    "left in this stage",
  );
  expect(original).toMatchObject({
    schema_version: 1,
    center_latitude_e7: 466000000,
    center_longitude_e7: 105000000,
    requested_side_meters: 480000,
    compression: { numerator: 30, denominator: 1 },
    year_ce: 600,
    seed: 1,
    reconstruction_profile: "circa600_v1",
    preparation: "automatic",
    hydrology_mode: "automatic",
  });
  // Hold the actual terrain requests to prove job completion alone cannot
  // uncover an unfinished scene. Activation and terrain are real.
  completed = true;
  await expect.poll(() => Boolean(rasterRoute)).toBe(true);
  await expect.poll(() => terrainRoutes.length).toBeGreaterThan(0);
  await expect(page.locator("#loading-phase")).toContainText("terrain");
  await expect(page.locator("#loading-screen")).toBeVisible();
  if (!rasterRoute) throw new Error("minimap request is missing");
  // Activation can put the map centre over water, away from the starting unit.
  // Move the camera off the start while loading to exercise that case on the
  // prepared fixture, whose safe start otherwise happens to be its centre.
  await page.evaluate(() => {
    location.hash = "x=40&y=40&zoom=1";
  });
  await expect(page.locator("#minimap")).toHaveAttribute("data-camera-x", "40");
  releaseTerrain = true;
  await Promise.all(terrainRoutes.map((route) => route.continue()));
  await expect(page.locator("#start-sequence")).toBeHidden();
  // The game opens before the bounded fine raster: the minimap is still
  // pending, or already showing the coarse stage, but never ready.
  await expect(page.locator("#minimap")).toHaveAttribute(
    "data-raster",
    /^(pending|coarse)$/,
  );
  await rasterRoute.continue();
  await expect(page.locator("#scene")).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(() => {
        const minimap = document.getElementById("minimap");
        const primary = document.getElementById("minimap-primary");
        const x = Number(minimap?.dataset["cameraX"]);
        const y = Number(minimap?.dataset["cameraY"]);
        const px = Number(primary?.getAttribute("cx")) * 2;
        const py = Number(primary?.getAttribute("cy")) * 2;
        return Math.hypot(x - px, y - py);
      }),
    )
    .toBeLessThan(0.1);
  await expect(page.locator("#scene")).toHaveAttribute(
    "data-chunks-pending",
    "0",
  );
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-player-colour",
    "orange",
  );
  await expect(page.locator("#minimap-primary")).toHaveAttribute(
    "fill",
    "#ff8000",
  );
  await expect(page.locator("#creator-toggle, #map-creator")).toHaveCount(0);
});

test("preparation errors explain the failure and Back restores the setup choices", async ({
  page,
}) => {
  await setup(page);
  await page
    .getByRole("button", { name: "Brittany coast", exact: true })
    .click();
  let original: Record<string, unknown> = {};
  await page.route("**/maps/jobs", async (route) => {
    if (route.request().method() === "GET") return route.fulfill({ json: [] });
    original = route.request().postDataJSON();
    await route.fulfill({ json: { id: 92 } });
  });
  await page.route("**/maps/jobs/92", async (route) => {
    await route.fulfill({
      json: {
        id: 92,
        state: "failed",
        request: original,
        preparation: { mode: "overview" },
        error: "Elevation source is unavailable.",
      },
    });
  });
  await page.getByRole("button", { name: "Start Game", exact: true }).click();
  await expect(page.locator("#loading-error")).toContainText(
    "Elevation source is unavailable",
  );
  await page.getByRole("button", { name: "Back to setup" }).click();
  await expect(page.getByRole("heading", { name: "Game Setup" })).toBeVisible();
  await expect(page.getByLabel("Starting latitude")).toHaveValue("48.39");
});

test("an activation rejection allows a fresh map request after Back", async ({
  page,
}) => {
  await setup(page);
  await page
    .getByRole("combobox", { name: "Map size", exact: true })
    .selectOption("30");
  let rejected = false;
  await page.route(/\/maps\/[0-9a-f]{64}$/, async (route) => {
    if (route.request().method() === "POST" && !rejected) {
      rejected = true;
      return route.fulfill({
        status: 400,
        contentType: "text/plain",
        body: "The stored map could not be opened.",
      });
    }
    await route.continue();
  });
  const requests: Record<string, unknown>[] = [];
  page.on("request", (request) => {
    if (
      request.method() === "POST" &&
      new URL(request.url()).pathname === "/maps/jobs"
    ) {
      requests.push(request.postDataJSON());
    }
  });
  await page.getByRole("button", { name: "Start Game", exact: true }).click();
  await expect(page.locator("#loading-error")).toContainText(
    "The stored map could not be opened.",
  );
  await page.getByRole("button", { name: "Back to setup" }).click();
  await page.getByRole("button", { name: "Alps", exact: true }).click();
  await page.getByRole("button", { name: "Start Game", exact: true }).click();
  await expect.poll(() => requests.length).toBe(2);
  expect(requests[0]?.["center_latitude_e7"]).toBe(488566000);
  expect(requests[1]?.["center_latitude_e7"]).toBe(466000000);
});

test("skirmish offers bounded AoE map sizes and persists the selection", async ({
  page,
}) => {
  const viewport = { width: 1280, height: 720 };
  await page.setViewportSize(viewport);
  await setup(page);
  const panel = await page.locator("#skirmish-form").boundingBox();
  if (!panel) throw new Error("setup panel is missing");
  expect(panel.x).toBeGreaterThanOrEqual(0);
  expect(panel.y).toBeGreaterThanOrEqual(0);
  expect(panel.x + panel.width).toBeLessThanOrEqual(viewport.width);
  expect(panel.y + panel.height).toBeLessThanOrEqual(viewport.height);
  const size = page.getByRole("combobox", { name: "Map size", exact: true });
  await expect(size).toHaveValue("480");
  await expect(size.locator("option")).toHaveText([
    "Tiny · 30 km square",
    "Small · 120 km square",
    "Large · 480 km square",
    "Country · 960 km square",
    "Giant · 1,920 km square",
    "Whole world",
  ]);
  await expect(page.locator("#skirmish-estimate")).toContainText(
    "8,000 × 8,000 tiles",
  );
  await size.selectOption("30");
  await expect(page.locator("#skirmish-estimate")).toContainText(
    "500 × 500 tiles",
  );
  await expect(page.locator("#map-crossing")).toHaveText(
    "Villager crossing: 10 min 25 s",
  );
  const compression = page.getByLabel("Map compression");
  await compression.fill("234.375");
  await expect(page.locator("#map-crossing")).toHaveText(
    "Villager crossing: 1 min 20 s",
  );
  await compression.fill("30");
  await size.selectOption("1920");
  await expect(page.locator("#skirmish-estimate")).toContainText("1,920 km");
  await page.reload();
  await page
    .getByRole("button", { name: "Single Player", exact: true })
    .click();
  await expect(size).toHaveValue("1920");
  await expect(page.locator("#start-size")).toHaveJSProperty(
    "tagName",
    "SELECT",
  );
});

test("map creation estimates the current stage from observed work on a large map", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const samples = await page.evaluate(async () => {
    const { createProgressModel } = await import(
      "/start/progress-model.js" as string
    );
    let clock = 0;
    const model = createProgressModel({
      now: () => clock,
      storage: localStorage,
      request: { size: 10_000, opponents: 99 },
    });
    model.update("sampling_overview", 200, 1_000);
    const first = model.sample();
    clock = 60_000;
    model.update("sampling_overview", 400, 1_000);
    const working = model.sample();
    clock = 120_000;
    model.update("sampling_overview", 400, 1_000);
    const stalled = model.sample();
    clock = 130_000;
    model.update("sampling_overview", 400, 2_000);
    const resized = model.sample();
    clock = 200_000;
    model.update("building_navigation", 0, 40);
    const newStage = model.sample();
    clock = 210_000;
    model.finish();
    return { first, working, stalled, resized, newStage, run: model.run };
  });
  expect(samples.first.etaMs).toBeNull();
  expect(samples.working.etaMs).toBe(180_000);
  expect(samples.stalled.etaMs).toBe(360_000);
  expect(samples.resized.etaMs).toBeNull();
  expect(samples.newStage.etaMs).toBeNull();
  expect(samples.newStage.fraction).toBeGreaterThanOrEqual(
    samples.working.fraction,
  );
  expect(samples.run.stages.sampling_overview).toBe(200_000);
  expect(samples.run.stages.building_navigation).toBe(10_000);
});

test("whole-run estimates use measured later stages from comparable runs", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const samples = await page.evaluate(async () => {
    const { createProgressModel } = await import(
      "/start/progress-model.js" as string
    );
    let clock = 0;
    const storage = {
      getItem: () =>
        JSON.stringify([
          {
            size: 10_000,
            opponents: 99,
            signature: "recorded",
            stages: { sampling_water: 200_000, opening_terrain: 30_000 },
          },
          {
            size: 960,
            opponents: 0,
            signature: "other",
            stages: { sampling_water: 10_000, opening_terrain: 10_000 },
          },
        ]),
    };
    const model = createProgressModel({
      now: () => clock,
      storage,
      request: { size: 10_000, opponents: 99, signature: "recorded" },
    });
    model.update("sampling_water", 10, 100);
    clock = 20_000;
    model.update("sampling_water", 30, 100);
    return model.sample();
  });
  expect(samples.etaMs).toBe(100_000);
  expect(samples.etaScope).toBe("run");
});
