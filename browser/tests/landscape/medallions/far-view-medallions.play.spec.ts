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

test("a General's picture fills his shield from edge to point", async ({
  page,
}) => {
  await page.goto("/dev/portraits.html?size=64");
  const seen = await page.evaluate(async () => {
    const { drawPortraitToken } = await import(
      "/navigation/landscape/units.js" as string
    );
    const art = document.createElement("canvas");
    art.width = art.height = 48;
    const paint = art.getContext("2d");
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 100;
    const context = canvas.getContext("2d");
    if (!paint || !context) throw new Error("no canvas");
    paint.fillStyle = "#00ff00";
    paint.fillRect(0, 0, 48, 48);
    drawPortraitToken(context, 50, 50, 60, 0, "#ff0000", art);
    // Just inside the rim: top corner, side, and the point below.
    return [
      [24, 28],
      [76, 28],
      [24, 50],
      [50, 76],
    ].map(([x = 0, y = 0]) =>
      Array.from(context.getImageData(x, y, 1, 1).data),
    );
  });
  for (const pixel of seen) expect(pixel).toEqual([0, 255, 0, 255]);
});
