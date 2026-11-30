import { expect } from "@playwright/test";
import { test } from "../../server.js";

test("close view projects separate boundary segments and clears removed zones", async ({
  page,
}) => {
  await page.route("**/domain-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<div id="selection-content"></div>',
    }),
  );
  await page.goto("/domain-test");
  await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { initSteward } = await import("/interface/steward/panel.js");
    initSteward();
    Reflect.get(window, "aoeSteward").update(
      [1, 1, 1, 2, 10, 10, 80, 10, 40, 80, 40, 130],
      "",
      [],
    );
  });
  const outline = page.locator('#steward-domain path[data-office="vassal"]');
  await expect(outline).toBeVisible();
  await expect(outline).toHaveAttribute("d", "M10,10L80,10M40,80L40,130");
  await expect(outline).toHaveAttribute("data-selected", "true");
  await page.evaluate(() =>
    Reflect.get(window, "aoeSteward").update([], "", []),
  );
  await expect(outline).toBeHidden();
});
