import { expect } from "@playwright/test";
import { test } from "../server.js";

test("software WebGPU runs a synthetic scene and camera moves", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const diagnostics = page.getByRole("status");
  await expect(diagnostics).toContainText("connected");
  await expect(diagnostics).toContainText(/adapter: .*WebGpu/);
  await expect(diagnostics).toContainText("scenario: smoke");
  await expect(diagnostics).toContainText("tick:");
  await expect(diagnostics).toContainText(/visible: [1-9]/);
  await page.keyboard.press("ArrowRight");
  await expect(diagnostics).toContainText("camera: 32,0");
  await page.keyboard.press("+");
  await expect(diagnostics).toContainText("zoom: 5.00");
});

test("native and browser replay hashes agree", async ({ page }) => {
  await page.goto("/diagnostics.html");
  // Document load does not await the asynchronous WASM initialization.
  await expect(page.getByRole("status")).toContainText("connected");
  const response = await page.request.get(
    "/replay-hash?scenario=smoke&ticks=20",
  );
  expect(response.ok()).toBe(true);
  const native = (await response.json()) as { hash: string };
  const wasm = await page.evaluate(async () => {
    const module = (await import(
      new URL("/diagnostics-pkg/aoe_client.js", location.href).href
    )) as {
      replay_hash(scenario: string, ticks: number): string;
    };
    return module.replay_hash("smoke", 20);
  });
  expect(wasm).toBe(native.hash);
});

test("scenario control changes the authoritative world and rejects invalid names", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const diagnostics = page.getByRole("status");
  await expect(diagnostics).toContainText("connected");
  try {
    await page.getByLabel("Scenario").selectOption("target-hotspot");
    await expect(diagnostics).toContainText("scenario: target-hotspot");
    await expect(diagnostics).toContainText("/ 128000");
    const invalid = await page.request.post("/scenario/not-a-scenario");
    expect(invalid.status()).toBe(400);
  } finally {
    await page.getByLabel("Scenario").selectOption("smoke");
    await expect(diagnostics).toContainText("scenario: smoke");
  }
});

test("two sessions subscribe independently and reconnect", async ({
  browser,
}) => {
  const first = await browser.newPage();
  const second = await browser.newPage();
  await Promise.all([
    first.goto("/diagnostics.html"),
    second.goto("/diagnostics.html"),
  ]);
  await expect(first.getByRole("status")).toContainText("connected");
  await expect(second.getByRole("status")).toContainText("connected");
  for (let i = 0; i < 16; i += 1) await second.keyboard.press("ArrowRight");
  await expect(second.getByRole("status")).toContainText("camera: 512,0");
  await expect(first.getByRole("status")).toContainText("camera: 0,0");
  await second.getByRole("button", { name: "Reconnect" }).click();
  await expect(second.getByRole("status")).toContainText("connected");
  await expect(second.getByRole("status")).toContainText("connection: 2");
  await expect(second.getByRole("status")).toContainText(/resident: [1-9]/);
  await Promise.all([first.close(), second.close()]);
});

test("unknown URL scenario shows visible configuration feedback", async ({
  page,
}) => {
  await page.goto("/diagnostics.html?scenario=invalid-demo");
  await expect(page.getByRole("alert")).toContainText(
    "Unknown scenario configuration",
  );
  await expect(page.getByRole("status")).toContainText("connected");
  await expect(page.getByRole("status")).toContainText("scenario: smoke");
});
