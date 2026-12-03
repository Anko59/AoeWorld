import { copyFileSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";

// The recorder runs these modules side by side in its work directory
// (workdir.rs), readiness.mjs among them: lay out the same directory.
const root = new URL("../../../crates/harness/src/ship/", import.meta.url);
const work = mkdtempSync(join(tmpdir(), "showcase-steps-"));
for (const [name, from] of [
  ["steps.mjs", "showcase/steps/steps.mjs"],
  ["pagestate.mjs", "showcase/steps/pagestate.mjs"],
  ["framing.mjs", "showcase/steps/framing.mjs"],
  ["readiness.mjs", "compare/capture/readiness.mjs"],
] as const) {
  copyFileSync(new URL(from, root), join(work, name));
}
const { runScript } = await import(pathToFileURL(join(work, "steps.mjs")).href);
const state = await import(pathToFileURL(join(work, "pagestate.mjs")).href);
const stuck = `<body data-start-state="loading">
<div id="connection">connected</div><p id="unsupported"></p>
<div id="loading-screen"><h1 id="loading-title">Opening your world</h1>
<p id="loading-phase">Opening terrain</p><p id="loading-error" hidden>nope</p></div>
<canvas id="scene" data-chunks-pending="3" data-chunks-failed="0" data-frame="4"></canvas>
<div id="minimap" data-raster="pending" data-map-hash="abc"></div></body>`;

const waitGame = (timeout_ms: number) => ({
  label: 'wait_for {"state":"game"}',
  ops: [
    {
      op: "wait",
      selector: 'body[data-start-state="game"]',
      timeout_ms,
      what: "the match on screen (body data-start-state=game)",
    },
  ],
});

test("loading server errors request a reconnect", async () => {
  const loading = {
    start_state: "loading",
    connection:
      "server error: invalid gameplay subscription region or revision",
  };
  expect(state.serverError(loading)).toBe(true);
  expect(state.serverError({ connection: "connected" })).toBe(false);
  expect(state.wantsReconnect(loading, null, 10_000)).toBe(false);
  const settled = 1000 + state.ERROR_SETTLE_MS;
  expect(state.wantsReconnect(loading, 1000, settled - 1)).toBe(false);
  expect(state.wantsReconnect(loading, 1000, settled)).toBe(true);
  expect(
    state.wantsReconnect({ ...loading, start_state: "game" }, 1000, 99_000),
  ).toBe(false);
});

test("steps reconnect a stuck server error", async ({ page }) => {
  await page.setContent(`${stuck}<button id="reconnect">Reconnect</button>`);
  await page.evaluate(() => {
    document
      .getElementById("connection")
      ?.replaceChildren(
        "server error: invalid gameplay subscription region or revision",
      );
    document.getElementById("reconnect")?.addEventListener("click", () => {
      document.getElementById("connection")?.replaceChildren("connected");
      document.body.dataset.startState = "game";
    });
  });
  await runScript(page, waitGame(30_000), 1);
  expect(await page.locator("#connection").textContent()).toBe("connected");
});

// Only the HUD publisher advances this revision, every 250 ms in the client.
// A camera read can therefore be current while the resource positions are old.
type GatherSetup = { clamp: boolean };

async function gatherPage(page: Page, clamp: boolean) {
  await page.setViewportSize({ width: 1280, height: 720 });
  // Serve the fixture at the game's origin: the current HUD imports its icon
  // module by absolute path, which cannot resolve from a data URL.
  await page.route("**/gather-fixture", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<body data-start-state="game" style="margin:0">
    <canvas id="scene" width="1280" height="720" data-hud-revision="0"></canvas>
    <div id="minimap" data-camera-x="100" data-camera-y="100" data-zoom="1"
      data-world-width="1000" data-world-height="1000"></div>
    <div id="resource-highlight"></div><div id="minimap-entities"></div><div id="minimap-resources"></div>
    <div id="selection" data-count="1"></div></body>`,
    }),
  );
  await page.goto("/gather-fixture");
  const setup = async ({ clamp }: GatherSetup) => {
    const moduleUrl = "/interface/details.js";
    const { updateDetails } = await import(moduleUrl);
    const publish = (x: number, y: number) =>
      updateDetails(new Float64Array([1, -1, 0, 0, 0, 0, 0, 0, 0, 0, x, y, 2]));
    publish(704, 300);
    const scene = document.getElementById("scene");
    const map = document.getElementById("minimap");
    if (!scene || !map) throw new Error("missing gather fixture");
    scene.addEventListener("contextmenu", (event) => {
      scene.dataset.clicked = JSON.stringify({
        x: event.clientX,
        y: event.clientY,
      });
      scene.dataset.clickedRevision = scene.dataset.hudRevision;
    });
    window.addEventListener(
      "hashchange",
      () => {
        const aim = new URLSearchParams(location.hash.slice(1));
        map.dataset.cameraX = aim.get("x") ?? "missing";
        map.dataset.cameraY = aim.get("y") ?? "missing";
        map.dataset.zoom = aim.get("zoom") ?? "missing";
        if (clamp) {
          map.dataset.cameraX = "90";
          map.dataset.cameraY = "90";
        }
        // Keep old coordinates long enough for two identical pre-move reads.
        setTimeout(() => {
          publish(650, 350);
        }, 500);
      },
      { once: true },
    );
  };
  await page.evaluate(setup, { clamp });
}

const gatherScript = {
  label: 'command {"action":"gather","resource":"food"}',
  ops: [
    { op: "gather", kind: 0, timeout_ms: 2000, what: "the food node framed" },
  ],
};

test("gather rejects pre-move HUD coordinates", async ({ page }) => {
  await gatherPage(page, false);
  await runScript(page, gatherScript, 1);
  const scene = page.locator("#scene");
  const revision = await scene.getAttribute("data-clicked-revision");
  const clicked = await scene.getAttribute("data-clicked");
  expect(revision).toBe("2");
  expect(JSON.parse(clicked ?? "null")).toEqual({ x: 650, y: 350 });
});
