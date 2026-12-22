import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("a dead General keeps a banded portrait for a minute where he fell", async ({
  page,
}) => {
  await page.clock.install();
  await page.route("**/landscape-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/landscape-test");
  await page.evaluate(async () => {
    const { initStrategic } = await import(
      "/navigation/strategic.js" as string
    );
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 1 },
    );
    strategic.frame([8000, 8000, 500, 500, 1280, 720, 0.04, 1]);
    strategic.fallen(500, 500);
  });
  const canvas = page.locator("#strategic-scene");
  await expect(canvas).toHaveAttribute("data-fallen", "1");
  await page.clock.fastForward(30_000);
  await expect(canvas).toHaveAttribute("data-fallen", "1");
  await page.clock.fastForward(31_000);
  await expect(canvas).toHaveAttribute("data-fallen", "0");
});

test("a portrait wears its role's tier, and tokens up to 40px use the small art", async ({
  page,
}) => {
  await page.goto("/dev/portraits.html?size=64");
  await expect(page.locator(".portrait")).toHaveCount(90);
  const rule = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const m = await import("/interface/hierarchy/medallion.js");
    return {
      tiers: [
        "Chancellor",
        "High Chaplain",
        "MasterOfCoin",
        "Governor",
        "Steward",
        "Pioneer",
      ].map((role) => m.tierOfRole(role)),
      hairlines: [40, 41].map(
        (size) =>
          m.medallion("General", size).querySelectorAll("circle").length,
      ),
    };
  });
  expect(rule.tiers).toEqual([
    "gold",
    "gold",
    "gold",
    "silver",
    "bronze",
    "bronze",
  ]);
  expect(rule.hairlines).toEqual([1, 2]);
});
