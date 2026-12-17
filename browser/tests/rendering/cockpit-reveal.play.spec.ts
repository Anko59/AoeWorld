import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";

type RevealWindow = Window & {
  revealTest: {
    frame(v: number[]): void;
    navigation(v: number[]): number[] | null;
    reset(): void;
  };
};
async function setup(page: Page) {
  await page.route("**/reveal-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/reveal-test");
  await page.evaluate(async () => {
    localStorage.setItem("aoeworld.resume-token", "fixture-match-one");
    sessionStorage.removeItem("aoeworld.cockpit-reveal");
    // @ts-expect-error Served browser module.
    const { initStrategic } = await import("/navigation/strategic.js");
    const s = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    (window as unknown as RevealWindow).revealTest = s;
    s.navigation([8000, 8000, 500, 500, 500, 500, 1280, 720, 0.5, 16, 1]);
    s.frame([8000, 8000, 500, 500, 1280, 720, 0.5, 0]);
  });
}
const far = (page: Page) =>
  page.evaluate(() =>
    (window as unknown as RevealWindow).revealTest.frame([
      8000, 8000, 500, 500, 1280, 720, 0.04, 1,
    ]),
  );
const camera = (page: Page) =>
  page.evaluate(() =>
    (window as unknown as RevealWindow).revealTest.navigation([
      8000, 8000, 500, 500, 500, 500, 1280, 720, 0.04, 16, 1,
    ]),
  );

test("pull-back reuses the village surface and a layer key restores the requested far camera", async ({
  page,
}) => {
  await setup(page);
  await far(page);
  await expect(page.locator("#cockpit-reveal")).toBeVisible();
  await camera(page);
  const state = await page.evaluate(() => {
    const s = (window as unknown as { revealTest: { cinematic(): boolean } })
      .revealTest;
    return {
      active: s.cinematic(),
      scale: document.documentElement.style.getPropertyValue("--reveal-scale"),
    };
  });
  expect(state.active).toBe(true);
  expect(Number(state.scale)).toBeGreaterThan(0);
  await page.keyboard.press("F3");
  const restored = await camera(page);
  expect(restored?.[2]).toBe(0.04);
  expect(await camera(page)).toBeNull();
  await expect(page.locator("#cockpit-reveal")).toBeHidden();
});

test("automatic reveal settles at the requested province camera", async ({
  page,
}) => {
  await setup(page);
  await page.clock.install();
  await far(page);
  await expect(page.locator("#cockpit-reveal")).toBeVisible();
  await camera(page);
  await page.clock.runFor(6000);
  expect((await camera(page))?.[2]).toBe(0.04);
  expect(await camera(page)).toBeNull();
  await expect(page.locator("#cockpit-reveal")).toBeHidden();
});

test("a stale cockpit restore cannot overwrite the saved tab on a same-seat reset", async ({
  page,
}) => {
  await setup(page);
  await page.evaluate(async () => {
    const s = (window as unknown as RevealWindow).revealTest;
    const show = () => s.frame([8000, 8000, 500, 500, 1280, 720, 0.04, 1]);
    // Resolve digests in request order at the next microtask checkpoint.
    crypto.subtle.digest = async () => new ArrayBuffer(32);
    show();
    document.querySelector<HTMLButtonElement>('[data-tab="trade"]')?.click();
    await Promise.resolve();
    // Two resets can arrive before either identity lookup completes.
    s.reset();
    show();
    s.reset();
    show();
  });
  await expect(page.locator('[data-tab="trade"]')).toHaveAttribute(
    "aria-selected",
    "true",
  );
});

test("a reset during restore still restores the visible saved tab", async ({
  page,
}) => {
  await setup(page);
  await page.evaluate(async () => {
    sessionStorage.setItem(
      "aoeworld.cockpit-layout",
      JSON.stringify({
        identity: "00".repeat(32),
        collapsed: false,
        tab: "stats",
      }),
    );
    let release!: (value: ArrayBuffer) => void;
    const pending = new Promise<ArrayBuffer>((resolve) => {
      release = resolve;
    });
    crypto.subtle.digest = () => pending;
    const s = (window as unknown as RevealWindow).revealTest;
    s.frame([8000, 8000, 500, 500, 1280, 720, 0.04, 1]);
    // No later frame arrives while the reconnected game is paused.
    s.reset();
    release(new ArrayBuffer(32));
    await pending;
  });
  await expect(page.locator('[data-tab="stats"]')).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await expect(page.locator("#cockpit-details")).toBeVisible();
});

test("a cockpit opened before connection saves the first connected choice", async ({
  page,
}) => {
  await setup(page);
  await page.evaluate(() => localStorage.removeItem("aoeworld.resume-token"));
  await far(page);
  await page.evaluate(() => {
    localStorage.setItem("aoeworld.resume-token", "fixture-match-one");
    document.querySelector<HTMLButtonElement>('[data-tab="trade"]')?.click();
  });
  await expect
    .poll(() =>
      page.evaluate(() =>
        JSON.parse(sessionStorage.getItem("aoeworld.cockpit-layout") ?? "null"),
      ),
    )
    .toMatchObject({ tab: "trade", collapsed: false });
});
