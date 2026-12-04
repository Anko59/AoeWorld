import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("the headquarters shows each office and sends a ruler's selected intent", async ({
  page,
}) => {
  await page.route("**/civic-office-fixture", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<p id="selection-load"></p><div id="minimap" data-camera-x="42" data-camera-y="37"></div>',
    }),
  );
  await page.route("**/match/offices/45", (route) => {
    expect(route.request().headers()["x-aoeworld-controller-token"]).toBe(
      "local-test-seat",
    );
    return route.fulfill({
      json: ["Viceroy", "Archbishop", "Spymaster", "Outrider"].map((rank) => ({
        rank,
        holder: 45,
        receiver: rank === "Outrider" ? { Local: { x: 21, y: 25 } } : "Realm",
        territory: { seat: { x: 21, y: 25 }, province: 8 },
        intent: { goal: { Civic: "Watch" }, at: { x: 42, y: 37 } },
        report: { tick: 40, strength: 1, working: 1 },
      })),
    });
  });
  await page.goto("/civic-office-fixture");
  await page.evaluate(async () => {
    localStorage.setItem("aoeworld.resume-token", "local-test-seat");
    const path = "/interface/steward/offices.js";
    const { initCivicOffices } = await import(path);
    initCivicOffices();
    const offices = Reflect.get(window, "aoeCivic");
    offices.select(45, 21, 25, 20);
    offices.bind((...args: number[]) =>
      Reflect.set(window, "officeOrder", args),
    );
  });

  await page.getByRole("button", { name: "Offices" }).click();
  const panel = page.getByRole("dialog", { name: "Offices" });
  for (const rank of ["Viceroy", "Archbishop", "Spymaster"]) {
    await expect(panel.getByRole("heading", { name: rank })).toBeVisible();
  }
  await expect(panel.getByText("Province 8 · 21, 25")).toHaveCount(1);
  await expect(panel.getByText("2s · 1 assigned · 1 working")).toHaveCount(4);

  await panel.getByLabel("Order").selectOption({ label: "Build an Outpost" });
  await panel.getByRole("button", { name: "Use map centre" }).click();
  await panel.getByRole("button", { name: "Give order" }).click();
  expect(await page.evaluate(() => Reflect.get(window, "officeOrder"))).toEqual(
    [9, 42, 37, 0, 0, 0],
  );
  await panel.getByLabel("Order").selectOption({
    label: "Balance healing, conversion and relics",
  });
  await panel.getByRole("button", { name: "Give order" }).click();
  expect(await page.evaluate(() => Reflect.get(window, "officeOrder"))).toEqual(
    [10, 42, 37, 0, 0, 0],
  );
  await panel.getByLabel("Office").selectOption({ label: "Outrider · 21, 25" });
  await panel.getByLabel("Order").selectOption({ label: "Watch a border" });
  await panel.getByRole("button", { name: "Give order" }).click();
  expect(await page.evaluate(() => Reflect.get(window, "officeOrder"))).toEqual(
    [8, 42, 37, 2, 21, 25],
  );
});

test("the far view shows authorized office sightings with size and age", async ({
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
            kind: "Army",
            player: 1,
            size: 12,
            at: { x: 41, y: 29 },
            seen: 160,
          },
          { kind: "Town", player: 1, size: 1, at: { x: 33, y: 23 }, seen: 120 },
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
  await expect(sightings.getByText("Army · 12 · seen 2s ago")).toBeVisible();
  await expect(sightings.getByText("Town · seen 4s ago")).toBeVisible();
});
