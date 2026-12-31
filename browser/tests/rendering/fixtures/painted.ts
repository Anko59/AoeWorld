import { expect, type Page } from "@playwright/test";
import { PNG } from "pngjs";

async function middle(page: Page) {
  // Read the compositor output in the middle of the map, away from the HUD.
  const scene = page.locator("#scene");
  await expect(scene).toHaveAttribute("data-view-painted", "true");
  await expect(scene).toHaveAttribute("data-chunks-failed", "0");

  // Stop submitting game frames while Chromium copies the displayed one.
  // The Playwright locator runs in its own world and still checks visibility.
  const resume = await page.evaluateHandle(() => {
    const frame = window.requestAnimationFrame;
    let release: () => void;
    const held = new Promise<void>((done) => {
      release = done;
    });
    window.requestAnimationFrame = (draw) =>
      frame.call(window, () => {
        void held.then(() => requestAnimationFrame(draw));
      });
    return () => {
      window.requestAnimationFrame = frame;
      release();
    };
  });
  const pixels = await scene.screenshot().finally(async () => {
    await resume.evaluate((release) => release());
    await resume.dispose();
  });
  const { data, width, height } = PNG.sync.read(pixels);
  const colors = new Set<number>();
  for (let y = Math.floor(height / 3); y < height / 2; y += 3)
    for (let x = Math.floor(width / 3); x < (2 * width) / 3; x += 3)
      colors.add(data.readUInt32BE(4 * (y * width + x)));
  return colors;
}

export async function painted(page: Page) {
  await expect.poll(async () => (await middle(page)).size).toBeGreaterThan(8);
}

export async function villageGrass(page: Page) {
  // At native scale the synthetic sheet has just two grass colours.
  // Read both and the blue sprite in the same frame, with no dirt underneath.
  await expect
    .poll(async () => {
      const colors = await middle(page);
      return {
        grass: colors.has(0x467837ff),
        blade: colors.has(0x2a5226ff),
        sprite: colors.has(0x4191f5ff),
        dirt: colors.has(0xa65c30ff) || colors.has(0x73361eff),
      };
    })
    .toEqual({ grass: true, blade: true, sprite: true, dirt: false });
}
