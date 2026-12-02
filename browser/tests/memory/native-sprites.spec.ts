import { expect } from "@playwright/test";
import { test } from "../../server.js";
import { forceWebGl } from "../rendering/backends.js";
import { syntheticManifest } from "../game-assets.js";
import { explorationFixture, memorySnapshot } from "./exploration-fixture.js";

test("zooming out releases native sprite downloads and keeps uploaded cells", async ({
  page,
}, info) => {
  const firefox = info.project.name === "firefox-webgl2";
  if (firefox) await forceWebGl(page);
  await page.addInitScript(() => {
    const raw = new WeakSet<ArrayBuffer>();
    const fetchBytes = Response.prototype.arrayBuffer;
    Response.prototype.arrayBuffer = async function () {
      const bytes = await fetchBytes.call(this);
      if (
        new URL(this.url, location.href).pathname ===
        "/asset-pack/manifest.json"
      )
        raw.add(bytes);
      return bytes;
    };
    const decode = TextDecoder.prototype.decode;
    TextDecoder.prototype.decode = function (bytes, options) {
      if (
        bytes &&
        ArrayBuffer.isView(bytes) &&
        raw.has(bytes.buffer as ArrayBuffer)
      ) {
        document.documentElement.dataset.manifestDecodedInPlace = "true";
      }
      return decode.call(this, bytes, options);
    };
  });
  await explorationFixture(page);
  const manifest = syntheticManifest();
  // Generated 25 × 45 green RGBA pixels followed by empty player and shadow
  // planes. The stored digest exercises the ordinary verified download path.
  const body = Buffer.from(
    "eNrtwzERACAMBLC3UREsaEAavqmLLiR3qazse56qqqqqswMAAAAAAAAAAB9orvSr/A==",
    "base64",
  );
  const chunk = {
    file: "tree.bin",
    bytes: body.length,
    hash: "df12b5dc7bc97457a20ab57ae64fa4e8e144692cfa171fd9571f707ff320f384",
  };
  const frames = manifest.frames.map((frame) =>
    frame.source.endsWith(":4652")
      ? {
          ...frame,
          x: 0,
          y: 0,
          native: { chunk: 0, offset: 0, length: body.length },
        }
      : frame,
  );
  let manifestReads = 0;
  await page.route("**/asset-pack/manifest.json", (route) => {
    manifestReads++;
    return route.fulfill({ json: { ...manifest, frames, chunks: [chunk] } });
  });
  let buildingManifestReads = 0;
  await page.route("**/asset-pack/buildings/manifest.json", (route) => {
    buildingManifestReads++;
    return route.fallback();
  });
  let downloads = 0;
  await page.route(
    (url) => url.pathname === "/asset-pack/tree.bin",
    (route) => {
      downloads++;
      return route.fulfill({ body, contentType: "application/octet-stream" });
    },
  );
  await page.goto("/?play=1#x=128&y=128&zoom=0.5");
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect
    .poll(async () => {
      const { owned } = await memorySnapshot(page);
      return {
        downloads,
        bytes: owned.native_chunk_bytes,
        resident: owned.native_resident_frames,
        failed: owned.native_failed,
      };
    })
    .toEqual({ downloads: 1, bytes: body.length, resident: 1, failed: 0 });
  expect(buildingManifestReads).toBe(1);
  await page.evaluate(() => {
    location.hash = "x=128&y=128&zoom=0.05";
  });
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "markers");
  await expect
    .poll(() =>
      page.evaluate(async () => {
        // @ts-expect-error Served browser module.
        const sprites = await import("/navigation/landscape/sprites.js");
        return sprites.spriteReady();
      }),
    )
    .toBe(true);
  expect(manifestReads).toBe(1);
  expect(buildingManifestReads).toBe(1);
  await expect(page.locator("html")).toHaveAttribute(
    "data-manifest-decoded-in-place",
    "true",
  );
  await expect
    .poll(async () => (await memorySnapshot(page)).owned.native_chunk_bytes)
    .toBe(0);
  await page.evaluate(() => {
    location.hash = "x=128&y=128&zoom=0.5";
  });
  await expect(page.locator("#scene")).toHaveAttribute("data-lod", "sprites");
  await expect(page.locator("#strategic-scene")).toBeHidden();
  const { owned } = await memorySnapshot(page);
  expect(owned.backend).toBe(firefox ? "webgl2" : "webgpu");
  expect(owned.native_failed).toBe(0);
  expect(owned.native_resident_frames).toBe(1);
  expect(owned.native_chunk_bytes).toBe(0);
  expect(downloads).toBe(1);
});
