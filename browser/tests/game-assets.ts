import type { Page } from "@playwright/test";
import { PNG } from "pngjs";

const terrainSourceColors = {
  grass: [70, 120, 55],
  ramp: [215, 72, 45],
  dirt: [166, 92, 48],
  paving: [250, 0, 250],
  water: [32, 104, 210],
  medium: [18, 60, 150],
  shore: [218, 185, 92],
} as const;

const terrainSourceAccents = {
  grass: [42, 82, 38],
  ramp: [170, 34, 22],
  dirt: [115, 54, 30],
  paving: [160, 0, 160],
  water: [80, 160, 220],
  medium: [46, 96, 176],
  shore: [164, 119, 54],
} as const;

type TerrainSource = {
  x: number;
  y: number;
  width: number;
  height: number;
  base: readonly number[];
  accent: readonly number[];
  frameCount: number;
  tiled?: boolean;
};

const terrainSources = new Map<number, TerrainSource>([
  [
    15008,
    {
      x: 0,
      y: 0,
      width: 97,
      height: 49,
      base: terrainSourceColors.grass,
      accent: terrainSourceAccents.grass,
      frameCount: 100,
      tiled: true,
    },
  ],
  [
    15007,
    {
      x: 1_000,
      y: 0,
      width: 25,
      height: 45,
      base: terrainSourceColors.ramp,
      accent: terrainSourceAccents.ramp,
      frameCount: 100,
      tiled: true,
    },
  ],
  [
    15000,
    {
      x: 0,
      y: 600,
      width: 25,
      height: 45,
      base: terrainSourceColors.dirt,
      accent: terrainSourceAccents.dirt,
      frameCount: 100,
      tiled: true,
    },
  ],
  [
    15010,
    {
      x: 1_300,
      y: 0,
      width: 25,
      height: 45,
      base: terrainSourceColors.shore,
      accent: terrainSourceAccents.shore,
      frameCount: 100,
      tiled: true,
    },
  ],
  [
    15018,
    {
      x: 1_600,
      y: 0,
      width: 25,
      height: 45,
      base: terrainSourceColors.paving,
      accent: terrainSourceAccents.paving,
      frameCount: 100,
      tiled: true,
    },
  ],
  [
    15002,
    {
      x: 1_000,
      y: 600,
      width: 25,
      height: 45,
      base: terrainSourceColors.water,
      accent: terrainSourceAccents.water,
      frameCount: 100,
      tiled: true,
    },
  ],
  [
    15016,
    {
      x: 1_300,
      y: 600,
      width: 25,
      height: 45,
      base: terrainSourceColors.medium,
      accent: terrainSourceAccents.medium,
      frameCount: 100,
      tiled: true,
    },
  ],
]);

type AtlasPages = { colored: Buffer; shadows: Buffer; empty: Buffer };

/**
 * Paints and encodes the three fixture pages. It takes no argument, so no
 * pixel can depend on a `gameAssets` call: those only shape the manifest.
 */
function encodeAtlasPages(): AtlasPages {
  const color = new PNG({ width: 2048, height: 2048 });
  const shadow = new PNG({ width: 2048, height: 2048 });
  const pixel = (x: number, y: number, rgb: readonly number[]) => {
    const offset = (y * 2048 + x) * 4;
    rgb.forEach((value, i) => (color.data[offset + i] = value));
    color.data[offset + 3] = 255;
  };
  for (const source of terrainSources.values()) {
    for (let frame = 0; frame < source.frameCount; frame += 1) {
      for (let y = 0; y < source.height; y += 1) {
        for (let x = 0; x < source.width; x += 1) {
          const accent = (x * 2 + y + frame) % 9 === 0;
          const frameX = source.tiled ? frame % 10 : frame;
          const frameY = source.tiled ? Math.floor(frame / 10) : 0;
          pixel(
            source.x + frameX * source.width + x,
            source.y + frameY * source.height + y,
            accent ? source.accent : source.base,
          );
        }
      }
    }
  }
  for (let y = 1_200; y < 1_245; y += 1)
    for (let x = 1_300; x < 1_325; x += 1) pixel(x, y, [65, 145, 245]);
  for (let y = 1_200; y < 1_245; y += 1)
    for (let x = 1_340; x < 1_365; x += 1) pixel(x, y, [235, 40, 200]);
  for (let y = 1_236; y < 1_243; y += 1)
    for (let x = 1_500; x < 1_519; x += 1) {
      const dx = (x - 1_509) / 9;
      const dy = (y - 1_239.5) / 3.5;
      if (dx * dx + dy * dy <= 1) shadow.data[(y * 2048 + x) * 4 + 3] = 128;
    }
  return {
    colored: PNG.sync.write(color),
    shadows: PNG.sync.write(shadow),
    empty: PNG.sync.write(new PNG({ width: 2048, height: 2048 })),
  };
}

// Encoded by the first synthetic call and kept for the Playwright worker's
// lifetime, so painting a megapixel and deflating three 2048x2048 pages is not
// repeated for every page of every test. Callers never get the buffers: they
// go only to route handlers, and `route.fulfill` only reads them.
let atlasPages: AtlasPages | undefined;

export function syntheticManifest(
  additionalSprites: readonly (readonly [number, number])[] = [],
  omitSprites: readonly number[] = [],
) {
  const frames = [
    ["graphics", 3008, 50],
    ["graphics", 3004, 50],
    ...additionalSprites.map(([id, count]) => ["graphics", id, count]),
    ...[15008, 15007, 15000, 15010, 15018, 15002, 15016].map((id) => [
      "terrain",
      id,
      100,
    ]),
    ["graphics", 435, 4],
    // Current resource roles need opaque bodies for CI silhouette proofs.
    // These generated pixels contain no original game assets.
    ["graphics", 2560, 4],
    ["graphics", 4479, 7],
    ["graphics", 4482, 7],
    ["graphics", 4652, 14],
    ["graphics", 2296, 14],
    ...[
      [3549, 34],
      [1910, 49],
      [1911, 49],
      [1912, 49],
      [1913, 49],
      [420, 30],
      [444, 5],
      [449, 5],
      [446, 5],
      [4480, 10],
      [3575, 140],
      [3980, 75],
      [376, 1],
      [4397, 3],
      // Scout Cavalry now uses its own dat stand/walk rows, rather than the
      // old generic mounted-unit sheet. Keep scale/anchor fixtures current.
      [2085, 50],
      [2089, 50],
    ].map(([id, count]) => ["graphics", id, count]),
  ].flatMap(([archive, id, count]) => {
    if (omitSprites.includes(Number(id))) return [];
    const source = terrainSources.get(Number(id));
    return Array.from({ length: Number(count) }, (_, frame) => ({
      source: `${archive}.drs:[32, 112, 108, 115]:${id}`,
      source_hash: "fixture",
      frame,
      page: 0,
      x: source
        ? source.x + (source.tiled ? frame % 10 : frame) * source.width
        : Number(id) === 2296
          ? 1_500
          : Number(id) === 4652
            ? 1_340
            : 1_300,
      y: source
        ? source.y + (source.tiled ? Math.floor(frame / 10) : 0) * source.height
        : 1_200,
      width: source?.width ?? 25,
      height: source?.height ?? 45,
      anchor_x: source ? 0 : 12,
      anchor_y: source ? 0 : 42,
    }));
  });
  return {
    version: 1,
    converter: "test fixture",
    input_hash: "fixture",
    buildings: [],
    building_data: "00",
    // Every converted pack carries these arrays, empty when it has no DE
    // native chunks or terrain recipes (the manifest parser requires them).
    chunks: [],
    terrains: [],
    frames,
    pages: [
      {
        color: "fixture-color.png",
        player: "fixture-mask.png",
        shadow: "fixture-shadow.png",
        outline: "fixture-mask.png",
        color_hash: "fixture",
        player_hash: "fixture",
        shadow_hash: "fixture",
        outline_hash: "fixture",
        width: 2048,
        height: 2048,
      },
    ],
  };
}

/** Public CI uses original generated fixtures; local runs use the real pack. */
export async function gameAssets(
  page: Page,
  forceSynthetic = false,
  additionalSprites: readonly (readonly [number, number])[] = [],
  omitSprites: readonly number[] = [],
): Promise<string> {
  if (!forceSynthetic) {
    const response = await page.request.get("/asset-pack/manifest.json");
    if (response.ok()) return "local AoE II pack";
  }
  const manifest = syntheticManifest(additionalSprites, omitSprites);
  atlasPages ??= encodeAtlasPages();
  const { colored, shadows, empty } = atlasPages;
  await page.route("**/asset-pack/*", async (route) => {
    const url = route.request().url();
    if (url.endsWith("manifest.json")) {
      await route.fulfill({ json: manifest });
    } else {
      await route.fulfill({
        contentType: "image/png",
        body: url.endsWith("fixture-color.png")
          ? colored
          : url.endsWith("fixture-shadow.png")
            ? shadows
            : empty,
      });
    }
  });
  await page.route("**/series-art/manifest.json", (route) =>
    route.fulfill({ json: { version: 1, series: [] } }),
  );
  for (const prefix of ["", "buildings/", "civilisations/"]) {
    await page.route(`**/asset-pack/${prefix}interface.json`, (route) =>
      route.fulfill({ json: {} }),
    );
  }
  // The client uses 404 to select its built-in defaults for absent private packs.
  // Mark only these two fixture replies so real server failures remain visible.
  for (const path of [
    "buildings/manifest.json",
    "civilisations/catalogue.bin",
  ]) {
    await page.route(`**/asset-pack/${path}`, (route) =>
      route.fulfill({ status: 404, headers: { "x-fixture": "absent-pack" } }),
    );
  }
  return "generated CI fixtures";
}
