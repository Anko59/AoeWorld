import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("many changes between two frames cost the far view one redraw", async ({
  page,
}) => {
  await page.route("**/redraws-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/redraws-test");
  const redraws = await page.evaluate(async () => {
    // @ts-expect-error Served browser module, outside the tooling project.
    const { initStrategic } = await import("/navigation/strategic.js");
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 0 },
    );
    const far = document.getElementById("strategic-scene");
    // The first frames also measure the panels, which may move a name.
    const settle = async () => {
      await new Promise((resolve) => setTimeout(resolve, 600));
      return Number(far?.dataset.redraws);
    };
    strategic.frame([1024, 1024, 500, 500, 1280, 720, 0.05, 1, 1]);
    const before = await settle();
    for (let score = 1; score <= 40; score++)
      window.dispatchEvent(
        new CustomEvent("aoe-scores", {
          detail: [0, 0, 1, 0, score, 0, 0, 0],
        }),
      );
    const atOnce = Number(far?.dataset.redraws) - before;
    return { atOnce, after: (await settle()) - before };
  });
  expect(redraws.atOnce).toBe(0);
  expect(redraws.after).toBeGreaterThan(0);
  expect(redraws.after).toBeLessThan(4);
});
