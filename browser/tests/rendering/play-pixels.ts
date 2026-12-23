import type { Page } from "@playwright/test";
import { PNG } from "pngjs";

export async function bluePixels(canvas: ReturnType<Page["locator"]>) {
  return countBlue(await canvas.screenshot());
}

// WebGL retains its last frame when the renderer skips an unchanged scene.
// Read that frame without waiting on the page compositor under GPU pressure.
export async function retainedBluePixels(canvas: ReturnType<Page["locator"]>) {
  const png = await canvas.evaluate(
    (element) =>
      (element as HTMLCanvasElement).toDataURL("image/png").split(",")[1] ?? "",
  );
  return countBlue(Buffer.from(png, "base64"));
}

function countBlue(png: Buffer) {
  const image = PNG.sync.read(png);
  let blue = 0;
  for (let i = 0; i < image.data.length; i += 4) {
    const y = Math.floor(i / 4 / image.width);
    // Interface icons also use blue; only count pixels in the visible world.
    if (y < 54 || y >= image.height - 208) continue;
    const r = image.data[i] ?? 0;
    const g = image.data[i + 1] ?? 0;
    const b = image.data[i + 2] ?? 0;
    if (b > 150 && b > r + 30 && b > g + 30) blue += 1;
  }
  return blue;
}
