import { expect, type BrowserContext } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { activateSyntheticMap } from "../../synthetic-map.js";
import { overviewTerrain, sampleFrames, zoom } from "../fixtures/bigview.js";
import { populationFixture } from "../fixtures/population.js";
import { profileGpu, readProfile, sampleOneSubmission } from "./trace.js";

test.use({ trace: "off", screenshot: "off" });

// Informational shared-host timings. API counts are deterministic diagnostics;
// neither these samples nor SwiftShader qualify the owner's physical GPU.
// The WebGL2 twin asserted nothing and only logged timings, so it is gone.
const backend = "webgpu";
{
  test(`${backend} population and village frame profile`, async ({
    page,
    baseURL,
  }, info) => {
    test.setTimeout(180_000);
    let villageContext: BrowserContext | undefined;
    try {
      await profileGpu(page);
      const assets = await gameAssets(page);
      const population = await populationFixture(page);
      await page.goto("/?play=1&perf=1#x=8192.5&y=8192.5&zoom=.25");
      try {
        await expect(page.locator("#connection")).toHaveText("connected", {
          timeout: 60_000,
        });
      } catch (error) {
        console.log(
          "Startup diagnostic:",
          await page.locator("#unsupported").textContent(),
        );
        throw error;
      }
      await expect(page.locator("#playground")).toHaveAttribute(
        "data-renderer",
        backend,
      );
      await activateSyntheticMap(page, true);
      await overviewTerrain(page);
      const sample = async (target = page) => {
        await readProfile(target, true);
        const timing = await sampleFrames(target);
        return { ...timing, api: await readProfile(target) };
      };
      const sprites = await sample();
      const spriteFrame = await sampleOneSubmission(page);
      await expect(page.locator("#playground")).toHaveAttribute(
        "data-renderer",
        backend,
      );
      {
        for (const operation of [
          "GPUDevice.createBuffer",
          "GPUDevice.createBindGroup",
          "GPUQueue.writeTexture",
          "GPUBuffer.mapAsync",
          "GPUDevice.createQuerySet",
        ]) {
          expect(spriteFrame[operation] ?? 0, operation).toBe(0);
        }
        // A retained packet whose bytes did not change uploads nothing, so a
        // submission may write zero times. More than one write per submission
        // would mean per-object upload churn is back.
        expect(spriteFrame["GPUQueue.writeBuffer"] ?? 0).toBeLessThanOrEqual(
          spriteFrame["GPUQueue.submit"] ?? 0,
        );
        expect(spriteFrame.contourInstances ?? 0).toBeLessThan(
          (spriteFrame.worldInstances ?? 0) / 100,
        );
      }
      console.log(
        `SPRITE STAGE ${backend}: ${JSON.stringify({ sprites, spriteFrame })}`,
      );
      await zoom(page, 700, "markers");
      const markers = await sample();
      await zoom(page, 10000, "map");
      const map = await sample();
      const villageBrowser = page.context().browser();
      if (!villageBrowser) throw new Error("Benchmark browser is unavailable");
      villageContext = await villageBrowser.newContext({
        baseURL,
        viewport: { width: 1280, height: 720 },
      });
      const villagePage = await villageContext.newPage();
      await page.close();
      await profileGpu(villagePage);
      await gameAssets(villagePage);
      await villagePage.request.post("/maps/reset");
      await villagePage.goto("/?play=1&perf=1");
      await expect(villagePage.locator("#connection")).toHaveText("connected", {
        timeout: 60_000,
      });
      await expect(villagePage.locator("#playground")).toHaveAttribute(
        "data-renderer",
        backend,
      );
      const village = await sample(villagePage);
      const villageFrame = await sampleOneSubmission(villagePage);
      await expect(villagePage.locator("#playground")).toHaveAttribute(
        "data-renderer",
        backend,
      );
      const browserVersion = villagePage.context().browser()?.version();
      const result = {
        backend,
        browser: browserVersion,
        assets,
        population,
        residentTrees: 81 * 1024,
        viewport: [1280, 720],
        mode: "existing idle frame sampler, plus a separately profiled single cache invalidation",
        sprites,
        spriteFrame,
        markers,
        map,
        village,
        villageFrame,
      };
      console.log(`SPRITE PROFILE ${JSON.stringify(result)}`);
      await info.attach("sprite-profile", {
        body: JSON.stringify(result, null, 2),
        contentType: "application/json",
      });
    } finally {
      await villageContext?.close();
    }
  });
}
