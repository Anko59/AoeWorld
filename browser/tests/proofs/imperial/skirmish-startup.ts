import { expect, type Page } from "@playwright/test";
import { mkdir, writeFile } from "node:fs/promises";

export type StartupProofOptions = {
  map?: [string, string, string, string];
  history?: unknown[];
  timeoutMs?: number;
  captureCityNames?: boolean;
  requireFreshMap?: boolean;
};

/** Opt-in, real-pack 99-AI measurement through the ordinary setup. */
export async function skirmishStartupProof(
  page: Page,
  url: string,
  label: string,
  options: StartupProofOptions = {},
) {
  const responses: unknown[] = [];
  page.on("response", async (response) => {
    const path = new URL(response.url()).pathname;
    if (!/^\/(skirmish|maps\/)/.test(path)) return;
    const body =
      path === "/skirmish" ? await response.json().catch(() => null) : null;
    responses.push({
      path,
      status: response.status(),
      timing: response.request().timing(),
      body,
    });
  });
  await page.addInitScript(({ map, history }) => {
    performance.setResourceTimingBufferSize(10_000);
    sessionStorage.setItem(
      "aoeworld.skirmish-map",
      JSON.stringify(map ?? ["46.6", "2.5", "960", "240"]),
    );
    sessionStorage.setItem("aoeworld.skirmish-opponents", "99");
    if (history)
      localStorage.setItem("aoeworld.load-history", JSON.stringify(history));
    const events: unknown[] = [];
    const loadingSamples: unknown[] = [];
    Reflect.set(window, "startupEvents", events);
    Reflect.set(window, "startupLoadingSamples", loadingSamples);
    document.addEventListener("DOMContentLoaded", () => {
      let loadingAt: number | null = null;
      let timer: number | null = null;
      const sampleLoading = () => {
        if (
          document.body.dataset.startState !== "loading" ||
          loadingAt === null
        )
          return;
        const report = Reflect.get(window, "aoeStart")?.loadingReport();
        loadingSamples.push({
          elapsedMs: Math.round(performance.now() - loadingAt),
          phase: document.getElementById("loading-phase")?.textContent,
          estimate: document.getElementById("loading-estimate")?.textContent,
          predictedMs: report?.trace.at(-1)?.eta,
        });
      };
      const observe = () => {
        const scene = document.getElementById("scene");
        const minimap = document.getElementById("minimap");
        if (
          document.body.dataset.startState === "loading" &&
          loadingAt === null
        ) {
          loadingAt = performance.now();
          sampleLoading();
          timer = window.setInterval(sampleLoading, 30_000);
        } else if (
          document.body.dataset.startState !== "loading" &&
          timer !== null
        ) {
          window.clearInterval(timer);
          timer = null;
        }
        events.push({
          ms: performance.now(),
          state: document.body.dataset.startState,
          frame: scene?.dataset.frame,
          pending: scene?.dataset.chunksPending,
          failed: scene?.dataset.chunksFailed,
          raster: minimap?.dataset.raster,
          hash: minimap?.dataset.mapHash,
          phase: document.getElementById("loading-phase")?.textContent,
        });
      };
      new MutationObserver(observe).observe(document.body, {
        subtree: true,
        attributes: true,
        attributeFilter: [
          "data-start-state",
          "data-chunks-pending",
          "data-raster",
        ],
        childList: true,
      });
      observe();
    });
  }, options);
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(`${url}?skipIntro=1`);
  await page
    .getByRole("button", { name: "Single Player", exact: true })
    .click();
  await expect(page.locator("#connection")).toHaveText("connected", {
    timeout: 90_000,
  });
  await expect(page.locator("#start-opponents")).toBeEnabled();
  await expect(page.locator("#start-opponents")).toHaveValue("99");
  const started = await page.evaluate(() => performance.now());
  await page.getByRole("button", { name: "Start Game", exact: true }).click();
  let failure: unknown;
  let playable: number | null = null;
  let aiCityNames: string[] | undefined;
  try {
    await expect(page.locator("#start-sequence")).toBeHidden({
      timeout: options.timeoutMs ?? 300_000,
    });
    await expect(page.locator("#scene")).toHaveAttribute(
      "data-chunks-pending",
      "0",
    );
    playable = await page.evaluate(() => performance.now());
    await mkdir("../.cache/startup", { recursive: true });
    await page.screenshot({ path: `../.cache/startup/${label}-playable.png` });
    if (options.captureCityNames) {
      await page.getByText("Scoreboard", { exact: true }).click();
      const labels = page
        .getByRole("table", { name: "Player scores" })
        .getByRole("rowheader");
      await expect(labels).toHaveCount(100);
      aiCityNames = await labels.evaluateAll((nodes) =>
        nodes
          .map(
            (node) =>
              node
                .querySelector(".diplomacy-name")
                ?.firstChild?.textContent?.trim() ?? "",
          )
          .filter((name) => name && !name.endsWith(" (you)")),
      );
      expect(aiCityNames).toHaveLength(99);
      expect(new Set(aiCityNames).size).toBe(99);
      await page.screenshot({
        path: `../.cache/startup/${label}-city-names.png`,
      });
    }
    // Measure the optional background work separately from the playable frame.
    await expect(page.locator("#minimap")).toHaveAttribute(
      "data-raster",
      "ready",
      { timeout: 180_000 },
    );
  } catch (error) {
    failure = error;
  }
  const result = await page.evaluate(() => ({
    ended: performance.now(),
    events: Reflect.get(window, "startupEvents"),
    loadingSamples: Reflect.get(window, "startupLoadingSamples"),
    generation: Reflect.get(window, "aoeStart")?.loadingReport(),
    resources: performance.getEntriesByType("resource").map((entry) => {
      const resource = entry as PerformanceResourceTiming;
      return {
        path: new URL(entry.name).pathname,
        start: entry.startTime,
        duration: entry.duration,
        bytes: resource.encodedBodySize,
        status: resource.responseStatus,
      };
    }),
  }));
  const firstEstimateMs = result.loadingSamples?.[0]?.predictedMs;
  const actualLoadingMs = result.generation?.run?.total;
  const firstEstimateError =
    typeof firstEstimateMs === "number" &&
    typeof actualLoadingMs === "number" &&
    Number.isFinite(firstEstimateMs) &&
    actualLoadingMs > 0
      ? {
          predictedMs: firstEstimateMs,
          actualMs: actualLoadingMs,
          errorMs: firstEstimateMs - actualLoadingMs,
          errorPercent:
            (100 * (firstEstimateMs - actualLoadingMs)) / actualLoadingMs,
        }
      : null;
  const run = result.generation?.run;
  if (
    options.requireFreshMap &&
    !failure &&
    (!firstEstimateError ||
      run?.cached !== false ||
      !(run?.stages?.sampling_water > 0))
  ) {
    failure = new Error(
      "The fresh-map proof requires a first ETA and a measured water-sampling stage.",
    );
  }
  await mkdir("../.cache/startup", { recursive: true });
  await page.screenshot({ path: `../.cache/startup/${label}.png` });
  await writeFile(
    `../.cache/startup/${label}.json`,
    JSON.stringify(
      {
        started,
        playable,
        aiCityNames,
        firstEstimateError,
        ...result,
        responses,
      },
      null,
      2,
    ),
  );
  console.log(
    JSON.stringify({
      label,
      startToPlayableMs: playable === null ? null : playable - started,
      firstEstimateError,
      completed: !failure,
    }),
  );
  if (failure) throw failure;
}
