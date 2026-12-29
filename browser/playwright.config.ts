import { defineConfig, devices } from "@playwright/test";

const chrome = { ...devices["Desktop Chrome"] };
Reflect.deleteProperty(chrome, "userAgent");
export default defineConfig({
  testDir: "./tests",
  outputDir: "../.cache/playwright-results",
  timeout: 120_000,
  expect: { timeout: 15_000 },
  retries: 0,
  workers: 1,
  forbidOnly: true,
  reporter: [
    ["list"],
    ["json", { outputFile: "../reports/e2e/playwright.json" }],
  ],
  use: {
    ...chrome,
    baseURL: process.env["AOE_BASE_URL"] ?? "http://127.0.0.1:8080",
    screenshot: "only-on-failure",
    // Continuous screencast readback queues behind SwiftShader. Keep DOM and
    // network evidence and the still on failure without competing with painted().
    trace: { mode: "retain-on-failure", screenshots: false },
  },
  projects: [
    {
      name: "webgpu",
      use: {
        launchOptions: {
          args: [
            "--use-angle=swiftshader",
            "--enable-unsafe-swiftshader",
            "--enable-unsafe-webgpu",
            "--ignore-gpu-blocklist",
            "--enable-gpu",
            "--enable-features=Vulkan",
            "--use-vulkan=swiftshader",
            "--use-webgpu-adapter=swiftshader",
            "--disable-vulkan-surface",
            // SwiftShader can queue seconds of stale frames before a readback.
            // Finish each compositor stage before drawing the next frame.
            "--run-all-compositor-stages-before-draw",
          ],
        },
      },
    },
    // Explicit source qualification and local art proofs use these projects.
    {
      name: "browser-defaults",
      testMatch: /(?:source-creator|shared-surfaces)\.spec\.ts$/,
    },
    { name: "canvas", testMatch: /shared-surfaces\.spec\.ts$/ },
    {
      name: "firefox-webgl2",
      testMatch: /ui-panel\.spec\.ts$/,
      use: {
        browserName: "firefox",
        launchOptions: { firefoxUserPrefs: { "webgl.force-enabled": true } },
      },
    },
  ],
});
