import { expect, type Page } from "@playwright/test";
import { test } from "../server.js";
import { writeFile } from "node:fs/promises";
import { gameAssets } from "./game-assets.js";
import { activateSyntheticMap } from "./synthetic-map.js";
import { processMemory, type ProcessMemory } from "./memory/process.js";
import { forceCanvas } from "./rendering/backends.js";
import { coverageProfile, profileCoverage } from "./memory/coverage-profile.js";

// Summed VmRSS of every Chromium process. 1 GiB until Playwright 1.65, whose
// Chromium 159 uses about 90 MB more on every backend for the same game
// (2026-11-25, same spec: canvas 0.80 -> 0.89 GB, browser-defaults 0.95 ->
// 1.04 GB, webgpu peaks 0.92-0.97 -> 0.94-1.06 GB locally; CI peaked at
// 1,117,335,552 bytes under webgpu). The budget keeps the old ~10% headroom
// over the observed peak; the game's growth checks below (16 MiB WASM, 64 MiB
// RSS swing) are unchanged.
const CHROMIUM_RSS_BUDGET = 1200 * 1024 * 1024;

// Frame capture adds compositor readbacks and retained image buffers to the
// workload being measured. Keep command/memory JSON, as in exploration.
test.use({ screenshot: "off", trace: "off" });

async function resizeAndPresent(page: Page, width: number, height: number) {
  const scene = page.locator("#scene");
  const before = Number(await scene.getAttribute("data-frame"));
  await page.setViewportSize({ width, height });
  await expect
    .poll(() =>
      scene.evaluate((element, previous) => {
        const canvas = element as HTMLCanvasElement;
        const painted =
          canvas.dataset["viewPainted"] === "true" &&
          Number(canvas.dataset["frame"]) > previous;
        return painted ? [canvas.width, canvas.height] : null;
      }, before),
    )
    .toEqual([width * 2, height * 2]);
}

async function cameraPosition(page: Page) {
  return page
    .locator("#minimap")
    .evaluate((element) => [
      element.dataset["cameraX"],
      element.dataset["cameraY"],
    ]);
}

async function wasmBytes(page: Page) {
  return page.evaluate(async () => {
    const module = (await import(
      new URL("/pkg/aoe_client.js", location.href).href
    )) as { default(): Promise<{ memory: WebAssembly.Memory }> };
    return (await module.default()).memory.buffer.byteLength;
  });
}

interface RendererMemory {
  backend: string;
  renderer: [string, number][];
}

async function rendererMemory(page: Page) {
  return page.evaluate(async () => {
    const module = (await import(
      new URL("/pkg/aoe_client.js", location.href).href
    )) as { client_memory_snapshot(): string };
    return JSON.parse(module.client_memory_snapshot()) as RendererMemory;
  });
}

test("dense forest resize and camera cycles keep backing and WASM memory bounded", async ({
  playwright,
  browserName,
  launchOptions,
  headless,
  channel,
  request,
}, testInfo) => {
  test.setTimeout(120_000);
  expect((await request.post("/maps/reset")).status()).toBe(204);
  // VmRSS covers the whole browser, including its shared GPU process. A new
  // context in the worker's browser still counts driver allocations retained
  // by earlier WebGL/WebGPU tests. Isolate this workload's process, preserving
  // the project's renderer flags and every backing, RSS and WASM limit.
  const browser = await playwright[browserName].launch({
    ...launchOptions,
    headless,
    channel,
  });
  try {
    const context = await browser.newContext({
      viewport: { width: 3840, height: 2160 },
      deviceScaleFactor: 2,
    });
    const session = await browser.newBrowserCDPSession();
    const page = await context.newPage();
    await profileCoverage(page);
    await gameAssets(page, true);
    if (testInfo.project.name === "canvas") {
      await forceCanvas(page);
    }
    await page.goto("/?play=1");
    await expect(page.locator("#playground")).toHaveAttribute(
      "data-assets",
      "aoe2-local",
    );
    if (testInfo.project.name !== "browser-defaults")
      await expect(page.locator("#playground")).toHaveAttribute(
        "data-renderer",
        testInfo.project.name === "canvas" ? "canvas2d" : "webgpu",
      );
    const scene = page.locator("#scene");
    await expect(scene).toHaveAttribute("data-view-painted", "true");
    const backing = await scene.evaluate((element) => {
      const canvas = element as HTMLCanvasElement;
      return [canvas.width, canvas.height];
    });
    expect((backing[0] ?? 0) * (backing[1] ?? 0)).toBeLessThanOrEqual(
      4_194_304,
    );
    expect(Math.max(...backing)).toBeLessThanOrEqual(4096);
    const maximumBackingMemory = await processMemory(session);
    const maximumBackingRenderer = await rendererMemory(page);
    await coverageProfile(page, true);
    // Check the maximum-size backing once, then exercise allocation reuse at
    // ordinary window sizes so the software renderer stays within the suite budget.
    await resizeAndPresent(page, 800, 450);
    // Collect discarded maximum-size surfaces before loading the forest.
    // The maximum backing itself was already sampled above.
    await page.requestGC();
    await activateSyntheticMap(page, true);
    await page.mouse.move(400, 225);
    await page.mouse.wheel(0, 5_000);
    await expect(scene).toHaveAttribute("data-lod", "map");
    await expect(scene).toHaveAttribute("data-view-painted", "true");
    // Start cycle one at the same GC boundary as the other five. Decoding the
    // dense fixture's 81 chunks leaves about 270 MB of renderer garbage that
    // only a collection frees (CI, 2026-12-19: 1.247 GB in a passing attempt,
    // 1.264 GB in a failing one, against the 1.258 GB budget, while the
    // collected state is 0.94 GB). Where the collector happens to run is not a
    // property of the game, so the setup is bounded after collection, like
    // every cycle; the uncollected sample stays in the evidence file.
    const fixtureBeforeCollection = await processMemory(session);
    await page.requestGC();
    const fixtureMemory = await processMemory(session);
    const samples: number[] = [];
    const residentSamples: ProcessMemory[] = [];
    const beforeCollectionSamples: ProcessMemory[] = [];
    const rendererSamples: RendererMemory[] = [];
    for (let cycle = 0; cycle < 6; cycle++) {
      for (const key of ["ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp"]) {
        const before = await cameraPosition(page);
        await page.keyboard.press(key);
        await expect.poll(() => cameraPosition(page)).not.toEqual(before);
        await expect(scene).toHaveAttribute("data-view-painted", "true");
      }
      await resizeAndPresent(page, 640, 360);
      await resizeAndPresent(page, 800, 450);
      await page.mouse.move(400, 225);
      samples.push(await wasmBytes(page));
      beforeCollectionSamples.push(await processMemory(session));
      // Compare retained memory at the same collection boundary. Otherwise
      // uncollected IPC/rendering temporaries and engine GC scheduling make RSS
      // grow despite flat WASM and renderer resource counts. Keep pre-GC RSS as
      // evidence and under the absolute ceiling below.
      await page.requestGC();
      residentSamples.push(await processMemory(session));
      rendererSamples.push(await rendererMemory(page));
      await writeFile(
        testInfo.outputPath("coverage-profile.json"),
        JSON.stringify(await coverageProfile(page)),
      );
    }
    // Allow allocator warm-up, then reject continuing linear-memory growth.
    const steady = samples.slice(2);
    const residentBytes = residentSamples.map((sample) => sample.residentBytes);
    const coverageBytes = [maximumBackingRenderer, ...rendererSamples].map(
      (memory) =>
        memory.backend === "webgl2"
          ? (memory.renderer.find(
              ([name]) => name === "gpu_texture_bytes",
            )?.[1] ?? NaN) -
            128 * 1024 * 1024
          : 0,
    );
    const evidence = testInfo.outputPath("dense-forest-memory.json");
    await writeFile(
      evidence,
      JSON.stringify({
        backing,
        isolation: "Fresh browser process with the project's launch options",
        maximumBackingMemory,
        fixtureBeforeCollection,
        fixtureMemory,
        maximumBackingRenderer,
        rendererSamples,
        coverageProfile: await coverageProfile(page),
        webglCoverageBytes: coverageBytes,
        rssBudgetBytes: CHROMIUM_RSS_BUDGET,
        wasmBytes: samples,
        chromiumProcessMemory: residentSamples,
        chromiumProcessMemoryBeforeCollection: beforeCollectionSamples,
        limitation:
          "Six synthetic camera/resize cycles; summed Chromium VmRSS includes shared pages, excludes host GPU allocations and thousands-of-units qualification",
      }),
    );
    await testInfo.attach("dense-forest-memory.json", {
      path: evidence,
      contentType: "application/json",
    });
    // Account the mask and depth even though they receive no RSS allowance.
    // Above one megapixel, half-size axes need only ceil-rounding headroom.
    for (const coverage of coverageBytes) {
      expect(coverage).toBeGreaterThanOrEqual(0);
      expect(coverage).toBeLessThanOrEqual((1_048_576 + 4096) * 5);
    }
    expect(Math.max(...steady) - Math.min(...steady)).toBeLessThanOrEqual(
      16 * 1024 * 1024,
    );
    expect(
      Math.max(
        maximumBackingMemory.residentBytes,
        fixtureMemory.residentBytes,
        ...residentBytes,
        ...beforeCollectionSamples.map((sample) => sample.residentBytes),
      ),
    ).toBeLessThanOrEqual(CHROMIUM_RSS_BUDGET);
    // Growth, not fluctuation: summed RSS wobbles by tens of MiB with no trend (20
    // idle CI runs: summed spread 11-48 MiB, the GPU process alone up to 33 MiB of
    // it, the renderer up to 22 MiB), so a bound on max - min of the sum failed on
    // noise (CI: 66-81 MiB). The largest rise of each process type is bounded
    // instead: the renderer, which holds the game's JS, DOM and WASM heap, at the old
    // 64 MiB, and the shared GPU process (the software renderer's driver heap) at 96.
    const rise = (type: string) => {
      let low = Infinity;
      let best = 0;
      for (const sample of residentSamples.slice(2)) {
        const bytes = sample.processes
          .filter((process) => process.type === type)
          .reduce((sum, process) => sum + process.residentBytes, 0);
        low = Math.min(low, bytes);
        best = Math.max(best, bytes - low);
      }
      return best;
    };
    expect(rise("renderer")).toBeLessThanOrEqual(64 * 1024 * 1024);
    expect(rise("GPU")).toBeLessThanOrEqual(96 * 1024 * 1024);
    await expect(page.locator("#connection")).toHaveText("connected");
    const commands = await coverageProfile(page);
    expect(commands.synchronous).toBe(0);
    // Initial ordinary size, then two sizes per cycle; no frame churn.
    expect(
      Object.values(commands.allocations).reduce(
        (sum, count) => sum + count,
        0,
      ),
    ).toBeLessThanOrEqual(13);
  } finally {
    await browser.close();
  }
});
