import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("map creation keeps an estimate while stage measurements start or reset", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const samples = await page.evaluate(async () => {
    const { createProgressModel } = await import(
      "/start/progress-model.js" as string
    );
    let clock = 0;
    const model = createProgressModel({
      now: () => clock,
      storage: localStorage,
      request: { size: 10_000, opponents: 99, compression: 1000 },
    });
    model.update("sampling_overview", 200, 1_000);
    const first = model.sample();
    clock = 60_000;
    model.update("sampling_overview", 400, 1_000);
    const working = model.sample();
    clock = 120_000;
    model.update("sampling_overview", 400, 1_000);
    const stalled = model.sample();
    clock = 130_000;
    model.update("sampling_overview", 400, 2_000);
    const resized = model.sample();
    clock = 200_000;
    model.update("building_navigation", 0, 40);
    const newStage = model.sample();
    clock = 210_000;
    model.finish();
    return { first, working, stalled, resized, newStage, run: model.run };
  });
  expect(samples.first.etaMs).toBeGreaterThan(0);
  expect(samples.first.etaScope).toBe("run");
  expect(samples.working.etaMs).toBeGreaterThan(180_000);
  expect(samples.stalled.etaMs - samples.working.etaMs).toBeGreaterThanOrEqual(
    180_000,
  );
  expect(samples.resized.etaMs).toBeGreaterThan(0);
  expect(samples.newStage.etaMs).toBeGreaterThan(0);
  expect(samples.newStage.fraction).toBeGreaterThanOrEqual(
    samples.working.fraction,
  );
  expect(samples.run.stages.sampling_overview).toBe(200_000);
  expect(samples.run.stages.building_navigation).toBe(10_000);
});

test("the first estimate uses recorded stage timing scaled to the new area", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const first = await page.evaluate(async () => {
    const { createProgressModel } = await import(
      "/start/progress-model.js" as string
    );
    const request = { size: 960, opponents: 7 };
    const earlierRun = {
      size: 480,
      opponents: 7,
      signature: "46.6|2.5|480|60",
      stages: { publishing_package: 200_000 },
    };
    const empty = createProgressModel({
      now: () => 0,
      storage: { getItem: () => null },
      request,
    });
    const recorded = createProgressModel({
      now: () => 0,
      storage: { getItem: () => JSON.stringify([earlierRun]) },
      request,
    });
    const cached = createProgressModel({
      now: () => 0,
      storage: {
        getItem: () => JSON.stringify([{ ...earlierRun, cached: true }]),
      },
      request,
    });
    return {
      empty: empty.sample(),
      recorded: recorded.sample(),
      cached: cached.sample(),
    };
  });
  expect(first.empty.etaMs).toBeGreaterThan(0);
  expect(first.recorded.etaMs - first.empty.etaMs).toBe(2_760_000);
  expect(first.cached.etaMs).toBe(first.empty.etaMs);
  expect(first.recorded.etaScope).toBe("run");
});

test("preparation work scales with the corresponding map area", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const weights = await page.evaluate(async () => {
    const { expectedMs } = await import("/start/progress-model.js" as string);
    const tileStages = ["publishing_package", "building_navigation"].map(
      (stage) =>
        [30, 60].map((compression) =>
          expectedMs(stage, { size: 960, opponents: 7, compression }),
        ),
    );
    const overview = [480, 10_000, 20_000, 24_000].map((size) =>
      expectedMs("sampling_overview", { size, opponents: 7 }),
    );
    return { tileStages, overview };
  });
  for (const [fine, coarse] of weights.tileStages)
    expect(coarse).toBe(fine / 4);
  expect(weights.overview[1]).toBeGreaterThan(weights.overview[0]);
  expect(weights.overview[1]).toBeLessThan(5 * weights.overview[0]);
  expect(weights.overview[3]).toBe(weights.overview[2]);
});

test("whole-run estimates use measured later stages from comparable runs", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const samples = await page.evaluate(async () => {
    const { createProgressModel } = await import(
      "/start/progress-model.js" as string
    );
    let clock = 0;
    const storage = {
      getItem: () =>
        JSON.stringify([
          {
            size: 10_000,
            opponents: 99,
            signature: "recorded",
            stages: { sampling_water: 200_000, opening_terrain: 30_000 },
          },
          {
            size: 960,
            opponents: 0,
            signature: "other",
            stages: { sampling_water: 10_000, opening_terrain: 10_000 },
          },
        ]),
    };
    const model = createProgressModel({
      now: () => clock,
      storage,
      request: { size: 10_000, opponents: 99, signature: "recorded" },
    });
    model.update("sampling_water", 10, 100);
    clock = 20_000;
    model.update("sampling_water", 30, 100);
    return model.sample();
  });
  expect(samples.etaMs).toBe(100_000);
  expect(samples.etaScope).toBe("run");
});

test("a fresh map job restores preparation work after a cached run", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const weights = await page.evaluate(async () => {
    const { createProgressModel } = await import(
      "/start/progress-model.js" as string
    );
    const request = {
      size: 10_000,
      opponents: 99,
      signature: "30|95|10000|1000",
    };
    const storage = {
      getItem: () => JSON.stringify([{ ...request, cached: true, stages: {} }]),
    };
    const model = createProgressModel({ now: () => 0, storage, request });
    const waterWeight = () =>
      model
        .weights()
        .find(([key]: [string, number, boolean]) => key === "sampling_water");
    const initial = waterWeight();
    model.update("preparing_sources", 0, 100);
    const afterSourcePreparation = waterWeight();
    model.update("activating", null, null);
    model.finish();
    return { initial, afterSourcePreparation, cached: model.run.cached };
  });
  expect(weights.initial?.[2]).toBe(true);
  expect(weights.afterSourcePreparation?.[2]).toBe(false);
  expect(weights.cached).toBe(false);
});
