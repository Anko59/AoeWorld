import { expect, type Page } from "@playwright/test";

/** Observe one real HUD refresh; counters and actor coordinates share it. */
export async function freshHud(page: Page) {
  await page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        const api = Reflect.get(window, "aoeInterface") as {
          numeric(values: Float64Array, status: string): void;
        };
        const original = api.numeric;
        api.numeric = (values, status) => {
          api.numeric = original;
          original.call(api, values, status);
          resolve();
        };
      }),
  );
}
export async function centerVillage(page: Page, select = false) {
  await page.keyboard.press("h");
  await freshHud(page);
  await expect
    .poll(async () =>
      page.locator("#scene").evaluate((canvas) => {
        const center = (
          JSON.parse(canvas.getAttribute("data-actors") ?? "[]") as {
            kind: string;
            x: number;
            y: number;
          }[]
        ).find((actor) => actor.kind === "TownCenter");
        return center
          ? Math.abs(center.x - innerWidth / 2) +
              Math.abs(center.y - innerHeight / 2)
          : Infinity;
      }),
    )
    .toBeLessThan(1);
  if (!select) await page.keyboard.press("Escape");
  await page.locator("#scene").focus();
}
