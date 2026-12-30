import type { Page } from "@playwright/test";
import { PNG } from "pngjs";

// The sizes of the two sets of imported menu frames, in art pixels.
const sizes = {
  definitive: { commands: 660, selection: 1368, minimap: 860, height: 413 },
  trial: { commands: 276, selection: 404, minimap: 344, height: 172 },
};

/** Plain generated frames in place of the imported menu art, at its real size. */
export async function menuFrames(page: Page, set: keyof typeof sizes) {
  const { height, ...widths } = sizes[set];
  const sheet = new PNG({ width: 1368, height: height * 4 });
  const panels: Record<string, object> = {};
  const rows = { ...widths, top: 1000 };
  for (const [row, [role, width]] of Object.entries(rows).entries()) {
    for (let y = row * height; y < (row + 1) * height; y += 1)
      for (let x = 0; x < width; x += 1)
        sheet.data.set([222, 196, 150, 255], (y * sheet.width + x) * 4);
    panels[`western-${role}`] = {
      page: "menu-frames.png",
      x: 0,
      y: row * height,
      width,
      height,
      page_width: sheet.width,
      page_height: sheet.height,
    };
  }
  const body = PNG.sync.write(sheet);
  await page.route("**/asset-pack/interface.json", (route) =>
    route.fulfill({ json: { panels } }),
  );
  await page.route("**/asset-pack/menu-frames.png", (route) =>
    route.fulfill({ contentType: "image/png", body }),
  );
}
