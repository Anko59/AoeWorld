import { expect } from "@playwright/test";
import { test } from "../../../server.js";

// Each case gives the page a named card and a time for its 40 land squares.
for (const [title, card, squareMs, said] of [
  ["a card draws: nothing is said", "GeForce GTX 1660", 0, false],
  ["the card's name is a program's", "ANGLE (SwiftShader Device)", 0, true],
  ["flat drawing alone misses the card", "GeForce GTX 1660", 20, true],
  ["no WebGL2 and no WebGPU", "none", 0, true],
  ["no WebGL2, but WebGPU has a card", "WebGPU", 0, false],
] as const)
  test(`the page says when it draws without the graphics card: ${title}`, async ({
    page,
  }) => {
    await page.clock.install();
    await page.route("**/drawing-test", (route) =>
      route.fulfill({
        contentType: "text/html",
        body: '<body data-start-state="menu"><div id="playground" data-renderer="webgl2"></div><p id="drawing-notice" role="status" hidden>No card</p>',
      }),
    );
    const sent: { card: string; square_ms: number }[] = [];
    await page.route("**/client/perf", async (route) => {
      sent.push(route.request().postDataJSON());
      await route.fulfill({ status: 204 });
    });
    await page.goto("/drawing-test");
    await page.evaluate(
      async ({ card, squareMs }) => {
        let now = 1;
        performance.now = () => now;
        Object.defineProperty(navigator, "gpu", {
          value: {
            requestAdapter: async () =>
              card === "WebGPU" ? { info: { isFallbackAdapter: false } } : null,
          },
        });
        HTMLCanvasElement.prototype.getContext = function (kind: string) {
          if (kind === "webgl2" && (card === "none" || card === "WebGPU"))
            return null;
          return kind === "2d"
            ? {
                fillRect() {},
                setTransform() {},
                drawImage: () => (now += squareMs / 40),
              }
            : {
                getExtension: (name: string) =>
                  name === "WEBGL_debug_renderer_info"
                    ? { UNMASKED_RENDERER_WEBGL: 1 }
                    : { loseContext() {} },
                getParameter: () => card,
              };
        } as unknown as typeof HTMLCanvasElement.prototype.getContext;
        // @ts-expect-error Served browser module.
        const { checkDrawing } = await import("/health/drawing.js");
        await checkDrawing(document.getElementById("drawing-notice"));
        // The next minute report carries what was found.
        // @ts-expect-error Served browser module.
        const { initFrameTelemetry } = await import("/dev/frame-telemetry.js");
        const telemetry = initFrameTelemetry();
        telemetry.session("seat");
        for (const delta of [0, 60_010]) {
          now += delta;
          telemetry.mark(0);
          telemetry.mark(21);
        }
        telemetry.view(0, 0);
        telemetry.publish(1, 0, 0, 0, 0, 0, 0, 0);
      },
      { card, squareMs },
    );
    await expect.poll(() => sent.length).toBe(1);
    expect(sent[0]?.card).toBe(card);
    expect(sent[0]?.square_ms).toBeCloseTo(squareMs, 3);
    const notice = page.locator("#drawing-notice");
    await expect(notice).toBeVisible({ visible: said });
    // It stays over the start menu, then 20 seconds in the game.
    await page.clock.fastForward(60_000);
    await expect(notice).toBeVisible({ visible: said });
    await page.evaluate(() => (document.body.dataset["startState"] = "game"));
    await expect(notice).toBeVisible({ visible: said });
    await page.clock.fastForward(20_001);
    await expect(notice).toBeHidden();
  });
