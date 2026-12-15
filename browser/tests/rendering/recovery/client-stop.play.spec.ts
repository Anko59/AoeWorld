import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";

async function openGame(page: Page, renderer = "canvas") {
  await gameAssets(page, true);
  await page.goto(`/?play=1#renderer=${renderer}`);
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect
    .poll(async () =>
      Number(await page.locator("#scene").getAttribute("data-frame")),
    )
    .toBeGreaterThan(0);
}

function stopped(page: Page, reason: string) {
  return page.context().waitForEvent("response", {
    predicate: (response) =>
      new URL(response.url()).pathname === "/client/stop" &&
      (response.request().postDataJSON() as { reason: string }).reason ===
        reason,
  });
}

test("a real WASM trap and duplicate error produce one report and a persistent banner", async ({
  page,
}) => {
  await openGame(page);
  const reports: string[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).pathname === "/client/stop") {
      reports.push((request.postDataJSON() as { reason: string }).reason);
    }
  });
  const response = stopped(page, "wasm-trap");
  await page.evaluate(() => {
    // An exported WASM function whose only instruction is unreachable.
    const bytes = new Uint8Array([
      0, 97, 115, 109, 1, 0, 0, 0, 1, 4, 1, 96, 0, 0, 3, 2, 1, 0, 7, 5, 1, 1,
      102, 0, 0, 10, 5, 1, 3, 0, 0, 11,
    ]);
    const trap = new WebAssembly.Instance(new WebAssembly.Module(bytes))
      .exports["f"] as () => void;
    setTimeout(trap, 0);
    setTimeout(() => {
      document.body.dataset["secondTrap"] = "true";
      trap();
    }, 50);
  });
  expect((await response).status()).toBe(204);
  await expect(page.locator("#game-error-message")).toContainText(
    "The game client crashed",
  );
  await expect(page.getByRole("link", { name: "Reload game" })).toBeVisible();
  await expect(page.locator("#connection")).toContainText("Client crashed");
  await expect(page.locator("body")).toHaveAttribute(
    "data-second-trap",
    "true",
  );
  expect(reports).toEqual(["wasm-trap"]);
});

test("a failed bootstrap download is visible before a game connects", async ({
  page,
}) => {
  await page.route("**/start/bootstrap.js", async (route) => {
    await route.fulfill({ status: 503, body: "unavailable" });
  });
  const response = stopped(page, "startup");
  await page.goto("/?play=1");
  const stopResponse = await response;
  expect(stopResponse.status()).toBe(204);
  expect(stopResponse.request().postDataJSON()).toMatchObject({
    reason: "startup",
    detail: expect.stringContaining("Unable to load the game scripts"),
  });
  const alert = page.getByRole("alert");
  await expect(alert).toContainText("The game client could not start");
  await expect(alert).toContainText("Unable to load the game scripts");
});

test("startup allocation failures are shown and reported before a game connects", async ({
  page,
}) => {
  await page.route("**/pkg/aoe_client.js", async (route) => {
    await route.fulfill({
      contentType: "text/javascript",
      body: "export default async () => { throw new RangeError('WebAssembly.Memory(): out of memory'); };",
    });
  });
  const response = stopped(page, "out-of-memory");
  await page.goto("/?play=1");
  expect((await response).status()).toBe(204);
  await expect(page.locator("#game-error")).toContainText("ran out of memory");
});

test("a startup error with a stack shows only its message line in the banner but keeps the stack in the report", async ({
  page,
}) => {
  await page.route("**/pkg/aoe_client.js", async (route) => {
    await route.fulfill({
      contentType: "text/javascript",
      body: "export default async () => { const error = new Error('startup banner message'); error.stack = 'Error: startup banner message\\n    at hiddenStackFrame (secret.js:1:1)\\n    at otherFrame (other.js:2:2)'; throw error; };",
    });
  });
  const response = stopped(page, "startup");
  await page.goto("/?play=1");
  const stopResponse = await response;
  expect(stopResponse.status()).toBe(204);
  const body = stopResponse.request().postDataJSON() as {
    reason: string;
    detail?: string;
  };
  expect(body.reason).toBe("startup");
  expect(body.detail).toContain("Error: startup banner message");
  expect(body.detail).toContain("hiddenStackFrame (secret.js:1:1)");
  const alert = page.getByRole("alert");
  await expect(alert).toContainText("The game client could not start");
  await expect(alert).toContainText("Error: startup banner message");
  await expect(alert).not.toContainText("hiddenStackFrame");
  await expect(alert).not.toContainText("secret.js");
  const unsupported = await page
    .locator("#unsupported")
    .evaluate((element) => element.textContent);
  expect(unsupported).toContain("startup banner message");
  expect(unsupported).not.toContain("hiddenStackFrame");
});

test("an unhandled promise rejection appears in the game and reaches the server", async ({
  page,
}) => {
  await openGame(page);
  const response = stopped(page, "unhandled-rejection");
  await page.evaluate(() => {
    setTimeout(() => {
      void Promise.reject(Object.create(null));
    }, 0);
  });
  expect((await response).status()).toBe(204);
  await expect(page.locator("#game-error")).toBeVisible();
});

test("Canvas 2D context loss reaches the banner and server", async ({
  page,
}) => {
  await openGame(page);
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-renderer",
    "canvas2d",
  );
  const response = stopped(page, "graphics-context");
  await page.locator("#scene").dispatchEvent("contextlost");
  expect((await response).status()).toBe(204);
  await expect(page.locator("#game-error")).toContainText(
    "The graphics renderer stopped",
  );
});

test("a lost WebGL2 context is reported even while the frame callback remains live", async ({
  page,
}) => {
  await openGame(page, "webgl2");
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-renderer",
    "webgl2",
  );
  const response = stopped(page, "graphics-context");
  await page.evaluate(() => {
    const canvas = document.querySelector<HTMLCanvasElement>("#scene");
    const extension = canvas
      ?.getContext("webgl2")
      ?.getExtension("WEBGL_lose_context");
    if (!extension) throw new Error("Cannot lose the game WebGL2 context");
    Reflect.set(window, "restore-webgl", () => extension.restoreContext());
    extension.loseContext();
  });
  expect((await response).status()).toBe(204);
  await expect(page.locator("#game-error")).toContainText(
    "The graphics renderer stopped",
  );
  await page.evaluate(() => {
    (Reflect.get(window, "restore-webgl") as () => void)();
  });
  await expect(page.locator("#game-error")).toBeHidden();
});

test("a blocked main thread is reported by the watchdog before it unblocks", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await openGame(page);
  const response = stopped(page, "frame-timeout");
  const start = Date.now();
  await page.evaluate(() => {
    setTimeout(() => {
      const until = performance.now() + 25_000;
      while (performance.now() < until) {
        // Keep the main thread unavailable to both game and UI callbacks.
      }
    }, 100);
  });
  expect((await response).status()).toBe(204);
  expect(Date.now() - start).toBeLessThan(25_000);
  await expect(page.locator("#game-error")).toContainText(
    "The game stopped responding",
  );
});

test("unfinished WebGL2 draws report a graphics stop with a live main thread", async ({
  page,
}) => {
  await page.addInitScript(() => {
    let hold = false;
    let waiting = false;
    window.addEventListener("hold-render-fences", () => {
      hold = true;
    });
    // Advance the graphics clock only after the renderer starts polling a
    // submitted fence. The real event loop and worker timers stay responsive.
    const now = performance.now.bind(performance);
    performance.now = () => now() + (waiting ? 61_000 : 0);
    const proto = WebGL2RenderingContext.prototype;
    const wait = proto.clientWaitSync;
    proto.clientWaitSync = function (...args) {
      if (!hold) return wait.apply(this, args);
      waiting = true;
      return this.TIMEOUT_EXPIRED;
    };
  });
  await openGame(page, "webgl2");
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-renderer",
    "webgl2",
  );
  const response = stopped(page, "graphics-context");
  await page.evaluate(() =>
    window.dispatchEvent(new Event("hold-render-fences")),
  );
  await page.keyboard.press("ArrowRight");
  expect((await response).status()).toBe(204);
  await expect(page.locator("#game-error")).toContainText(
    "The graphics renderer stopped",
  );
});
