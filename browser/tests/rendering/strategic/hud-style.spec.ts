import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("the HUD follows the menu, selection and build mode", async ({ page }) => {
  await page.route("**/hud-style", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<!doctype html><html data-lod="map"><head>
        <link rel="stylesheet" href="/interface/game.css">
        <link rel="stylesheet" href="/interface/bottom-menu.css"></head>
        <body><main id="playground">
          <canvas id="scene"></canvas>
          <section id="bottom-panel">
            <section id="selection" data-count="0"></section>
          </section>
        </main></body></html>`,
    }),
  );
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto("/hud-style");
  await page.evaluate(async () => {
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initTokens } = await import("/navigation/tokens.js");
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initMapKey } = await import("/navigation/landscape/key.js");
    initTokens().show(true);
    initMapKey().show(true);
    document
      .getElementById("strategic-tokens")
      ?.append(document.createElement("button"));
  });
  const button = page.locator("#strategic-tokens button");
  const key = page.locator("#strategic-map-key");
  const panel = page.locator("#bottom-panel");
  await expect(button).toHaveCSS("pointer-events", "auto");
  await expect(key).toHaveCSS("bottom", "16px");
  await page.evaluate(() => {
    document.getElementById("scene")?.setAttribute("data-order-mode", "build");
    document.getElementById("selection")?.setAttribute("data-count", "1");
  });
  await expect(button).toHaveCSS("pointer-events", "none");
  await expect(key).toHaveCSS("bottom", "220px");
  const setFrame = (native: boolean) =>
    page.evaluate(async (value) => {
      // @ts-expect-error Served browser module, outside the tooling project.
      const { setFrameMode } = await import("/interface/panel-frame.js");
      setFrameMode(value);
    }, native);
  await setFrame(true);
  await expect(panel).toHaveAttribute("data-frame", "native");
  for (const [width, bottom] of [
    [1280, 214],
    [1100, 174],
    [900, 144],
    [768, 114],
    [1920, 268],
  ] as const) {
    await page.setViewportSize({ width, height: 720 });
    await expect(key).toHaveCSS("bottom", `${bottom}px`);
  }
  await page.setViewportSize({ width: 1100, height: 720 });
  await setFrame(false);
  await expect(panel).toHaveAttribute("data-frame", "none");
  await expect(key).toHaveCSS("bottom", "220px");
  await page.evaluate(() => {
    document.getElementById("scene")?.removeAttribute("data-order-mode");
    document.getElementById("selection")?.setAttribute("data-count", "0");
  });
  await expect(button).toHaveCSS("pointer-events", "auto");
  await expect(key).toHaveCSS("bottom", "16px");
});
