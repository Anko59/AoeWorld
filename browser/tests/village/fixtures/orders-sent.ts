import type { Page } from "@playwright/test";

/**
 * Right-clicks and returns how many frames the page sent while it handled the
 * press. An order leaves inside that handler, so there is nothing to wait for.
 */
export async function sentByRightClick(page: Page, x: number, y: number) {
  await page.evaluate(() => {
    const seen = { presses: 0, frames: 0, pressing: false };
    Object.assign(window, { rightClick: seen });
    addEventListener(
      "pointerdown",
      (event) => {
        if (event.button !== 2) return;
        seen.presses += 1;
        seen.pressing = true;
        setTimeout(() => (seen.pressing = false), 0);
      },
      { capture: true, once: true },
    );
    const send = Reflect.get(WebSocket.prototype, "send") as (
      data: unknown,
    ) => void;
    WebSocket.prototype.send = function (this: WebSocket, data) {
      if (seen.pressing) seen.frames += 1;
      send.call(this, data);
    };
  });
  await page.mouse.click(x, y, { button: "right" });
  return page.evaluate(
    () =>
      (window as unknown as { rightClick: { presses: number; frames: number } })
        .rightClick,
  );
}
