import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("no headquarters panel offers the abstract offices dialog or its report", async ({
  page,
}) => {
  const report = await page.request.get("/match/offices/0");
  expect(report.status()).toBe(404);
  await page.goto("/");
  await expect(page.locator("#civic-offices-open")).toHaveCount(0);
  await expect(page.locator("#civic-offices")).toHaveCount(0);
});

test("the far view shows the ships' sightings with size and age", async ({
  page,
}) => {
  await page.route("**/intelligence-map-fixture", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="map" width="800" height="500"></canvas>',
    }),
  );
  await page.route("**/match/intelligence?*", (route) => {
    expect(route.request().headers()["x-aoeworld-controller-token"]).toBe(
      "local-test-seat",
    );
    const url = new URL(route.request().url());
    expect(url.searchParams.get("x")).toBe("40");
    return route.fulfill({
      json: {
        tick: 200,
        hz: 20,
        contacts: [
          {
            kind: "Fleet",
            player: 1,
            size: 12,
            at: { x: 41, y: 29 },
            seen: 160,
          },
          { kind: "Dock", player: 1, size: 1, at: { x: 33, y: 23 }, seen: 120 },
        ],
      },
    });
  });
  await page.goto("/intelligence-map-fixture");
  await page.evaluate(async () => {
    localStorage.setItem("aoeworld.resume-token", "local-test-seat");
    const path = "/navigation/landscape/intelligence.js";
    const { initIntelligence } = await import(path);
    const intel = initIntelligence(() => {});
    await intel.poll([120, 120, 40, 35, 800, 500, 0.03, 1]);
    const canvas = document.getElementById("map") as HTMLCanvasElement;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("Missing map canvas");
    intel.draw(ctx, ([x, y]: [number, number]) => [x * 9, y * 9], 800, 500, 1);
  });
  const sightings = page.getByRole("region", {
    name: "Intelligence sightings",
  });
  await expect(sightings.getByText("Fleet · 12 · seen 2s ago")).toBeVisible();
  await expect(sightings.getByText("Dock · seen 4s ago")).toBeVisible();
});
