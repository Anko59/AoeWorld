import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { army, expectAt, pixel } from "./minimap.js";

const right = { button: "right" } as const;
test("a right-click on the map cancels a far-view production destination and orders nothing", async ({
  page,
}) => {
  test.setTimeout(90_000);
  const orders = await army(page);
  await page.evaluate(() => {
    location.hash = "x=8192.5&y=8192.5&zoom=.04";
  });
  const html = page.locator("html");
  await expect(html).toHaveAttribute("data-lod", /^(map|markers)$/);
  // The first far view slides the minimap in; measure it afterwards.
  await page.waitForFunction(
    () => sessionStorage.getItem("aoeworld.cockpit-reveal") !== null,
  );
  await expect(html).not.toHaveAttribute("data-cockpit-reveal", /.+/, {
    timeout: 15_000,
  });
  const destination = page.locator("#units-here-destination");
  await expect(destination).toBeEnabled();
  await destination.evaluate((button) => (button as HTMLButtonElement).click());
  await expect(destination).toHaveAttribute("aria-pressed", "true");
  const at = await pixel(page, { x: 11_000, y: 7_000 });
  await page.mouse.click(at.x, at.y, right);
  await expect(destination).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator("#units-here-status")).toHaveText(
    "Order cancelled.",
  );
  // The selection is kept, so the next press is an order: the only one.
  await page.mouse.click(at.x, at.y, right);
  await expect.poll(() => orders.length).toBeGreaterThan(0);
  expect(orders).toHaveLength(1);
  await expectAt(page, orders[0], at);
});
