import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";

// A lost WebGPU device reloads the page with `renderer=webgl2`, which alone
// opens the game without its start screens (#2637).
test.beforeEach(async ({ page, request }) => {
  test.setTimeout(120_000);
  expect((await request.post("/maps/reset")).status()).toBe(204);
  await gameAssets(page, true);
  await page.addInitScript(() => {
    const prototype = (
      Reflect.get(window, "GPUAdapter") as {
        prototype: {
          requestDevice(...args: unknown[]): Promise<{ destroy(): void }>;
        };
      }
    ).prototype;
    const requestDevice = prototype.requestDevice;
    prototype.requestDevice = async function (...args) {
      const device = await Reflect.apply(requestDevice, this, args);
      window.addEventListener("fail-gpu", () => device.destroy());
      return device;
    };
    // Every start screen this document passes through.
    const seen: string[] = [];
    Reflect.set(window, "startStates", seen);
    new MutationObserver(() => {
      const state = document.body?.dataset["startState"];
      if (state && seen.at(-1) !== state) seen.push(state);
    }).observe(document, {
      subtree: true,
      attributes: true,
      attributeFilter: ["data-start-state"],
    });
  });
});

async function drawnWith(page: Page, renderer: string) {
  await expect(page.locator("#playground")).toHaveAttribute(
    "data-renderer",
    renderer,
    { timeout: 60_000 },
  );
}

async function openMenu(page: Page, fragment = "") {
  await page.goto(`/?introStills=1${fragment}`);
  await page.locator("#entry-intro").click();
  await expect(page.locator("#main-menu")).toBeVisible();
  await drawnWith(page, "webgpu");
}

async function restart(page: Page) {
  await page.evaluate(() => window.dispatchEvent(new Event("fail-gpu")));
  await drawnWith(page, "webgl2");
}

async function expectNoIntroOrGame(page: Page) {
  const states = await page.evaluate(
    () => Reflect.get(window, "startStates") as string[],
  );
  expect(states).not.toContain("intro");
  expect(states).not.toContain("game");
}

test("a renderer restart on the main menu returns to the main menu", async ({
  page,
}) => {
  await openMenu(page);
  await restart(page);
  await expect(page.locator("#main-menu")).toBeVisible();
  await expectNoIntroOrGame(page);

  // The address still asks for WebGL2; a reload by hand keeps the menu too.
  await page.reload();
  await drawnWith(page, "webgl2");
  await expect(page.locator("#main-menu")).toBeVisible();
  await expectNoIntroOrGame(page);
});

test("a renderer restart in the game setup returns to it with its choices", async ({
  page,
}) => {
  await openMenu(page);
  await page
    .getByRole("button", { name: "Single Player", exact: true })
    .click();
  await page.getByLabel("Map compression").fill("60");
  await page.getByRole("radio", { name: "Purple", exact: true }).check();
  await restart(page);
  await expect(page.getByRole("heading", { name: "Game Setup" })).toBeVisible();
  await expect(page.getByLabel("Map compression")).toHaveValue("60");
  await expect(
    page.getByRole("radio", { name: "Purple", exact: true }),
  ).toBeChecked();
  await expectNoIntroOrGame(page);
});

async function expectPlace(page: Page, latitude: string, longitude: string) {
  await expect
    .poll(async () => [
      Number(await page.locator("#start-latitude").inputValue()),
      Number(await page.locator("#start-longitude").inputValue()),
    ])
    .toEqual([Number(latitude), Number(longitude)]);
}

test("a renderer restart keeps the place of a shared link", async ({
  page,
}) => {
  await openMenu(page, "#map=48.85,-2.35");
  await restart(page);
  await expect(page.locator("#main-menu")).toBeVisible();
  await expectPlace(page, "48.85", "-2.35");
  await expectNoIntroOrGame(page);
});

test("a renderer restart keeps a place picked after a shared link", async ({
  page,
}) => {
  await openMenu(page, "#map=48.85,-2.35");
  await page
    .getByRole("button", { name: "Single Player", exact: true })
    .click();
  await page.locator("#world-picker").press("ArrowUp");
  const latitude = await page.locator("#start-latitude").inputValue();
  const longitude = await page.locator("#start-longitude").inputValue();
  expect(Number(latitude)).toBeGreaterThan(48.85);
  await restart(page);
  await expect(page.getByRole("heading", { name: "Game Setup" })).toBeVisible();
  await expectPlace(page, latitude, longitude);
  await expectNoIntroOrGame(page);
});
