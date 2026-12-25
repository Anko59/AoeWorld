import type { Page } from "@playwright/test";
import { gameAssets } from "../../game-assets.js";

// The stubbed theme pack: every family piece is one small square.
const CODES = ["WEST", "ASIA", "NOMAD", "MEDI"];
const PIECES = [
  "topbar",
  "resource-panel",
  "menu-panel",
  "parchment",
  "stone",
  "table",
];
const art = (page: string) => ({
  page,
  x: 0,
  y: 0,
  width: 8,
  height: 8,
  page_width: 8,
  page_height: 8,
});
const roster = [
  ["Britons", 1],
  ["Japanese", 2],
  ["Mongols", 3],
  ["Byzantines", 4],
].map(([name, id]) => ({
  id,
  name,
  era: "base",
  summary: "Test",
  emblem: `/civilisations/${id}/emblem`,
}));
const families = {
  Britons: "WEST",
  Japanese: "ASIA",
  Mongols: "NOMAD",
  Byzantines: "MEDI",
};

export async function stub(page: Page, withPack: boolean) {
  await gameAssets(page, true);
  await page.route("**/asset-pack/interface.json", (route) => {
    if (!withPack) return route.fulfill({ status: 404, body: "No pack" });
    const panels: Record<string, unknown> = {
      "plank-normal": art("theme.svg"),
      slip: art("theme.svg"),
      "stat-food": art("theme.svg"),
      "stat-gold": art("theme.svg"),
      "icon-menu": art("theme.svg"),
      "banner-blue": art("theme.svg"),
    };
    for (const code of CODES) {
      for (const piece of PIECES) panels[`${code}-${piece}`] = art("theme.svg");
      for (const age of ["dark", "feudal", "castle", "imperial"])
        for (const hover of ["", "-hover"])
          panels[`${code}-shield-${age}${hover}`] = art("theme.svg");
    }
    return route.fulfill({ json: { units: {}, panels, families } });
  });
  await page.route("**/asset-pack/theme.svg", (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#a52"/></svg>',
    }),
  );
  await page.route("**/civilisations", (route) =>
    route.fulfill({ json: roster }),
  );
  await page.route("**/civilisations/*/emblem", (route) =>
    route.fulfill({
      contentType: "image/svg+xml",
      body: '<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>',
    }),
  );
}

// The notes under food and wood hang below the bar on purpose, and show or not by
// what the test world happens to owe. A test of the bar itself leaves them out.
export const hideStockNotes = (page: Page) =>
  page.addStyleTag({
    content:
      "#food-lasts,#food-upkeep-shortage,#wood-upkeep-shortage{display:none!important}",
  });
