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
    offices.bind((...args: number[]) => Reflect.set(window, "officeOrder", args));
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
  expect(await page.evaluate(() => Reflect.get(window, "officeOrder"))).toEqual([
    9, 42, 37, 0, 0, 0,
  ]);
  await panel.getByLabel("Office").selectOption({ label: "Outrider · 21, 25" });
  await panel.getByLabel("Order").selectOption({ label: "Watch a border" });
  await panel.getByRole("button", { name: "Give order" }).click();
  expect(await page.evaluate(() => Reflect.get(window, "officeOrder"))).toEqual([
    8, 42, 37, 2, 21, 25,
  ]);
});
