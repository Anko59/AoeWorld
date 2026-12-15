import { expect } from "@playwright/test";
import { isolatedTest as test } from "../../../server.js";
import { nativeMenu } from "../fixtures/native-menu.js";

const states = {
  unit: ".seal-fill",
  mixed: ".army-stack",
  training: "#production-label",
  building: "#building-hp",
  buildings: ".bov-row",
  ranger: "#ranger-orders",
  villagers: ".job-tile",
};

function overflow(root: Element) {
  const panel = root.getBoundingClientRect();
  const problems: string[] = [];
  for (const node of root.querySelectorAll("*")) {
    const box = node.getBoundingClientRect();
    const style = getComputedStyle(node);
    if (!box.width || !box.height || style.visibility === "hidden") continue;
    const name = node.id || node.getAttribute("class") || node.tagName;
    if (
      box.left < Math.max(panel.left, 0) - 0.5 ||
      box.right > Math.min(panel.right, innerWidth) + 0.5 ||
      box.top < Math.max(panel.top, 0) - 0.5 ||
      box.bottom > Math.min(panel.bottom, innerHeight) + 0.5
    )
      problems.push(name + " outside");
    if (node.textContent?.trim() && node.scrollWidth > node.clientWidth)
      problems.push(name + " text overflow");
  }
  return problems;
}

for (const [width, height] of [
  [1366, 768],
  [1920, 1080],
] as const) {
  test(`selection board at ${width}`, async ({ page }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height });
    await nativeMenu(page);
    await page.addScriptTag({
      path: new URL("./states.js", import.meta.url).pathname,
    });
    await page.waitForFunction(() => "showCentre" in window);
    const panel = page.locator("#selection");
    for (const size of ["full", "minimized"]) {
      if (size === "minimized") await page.locator("#selection-size").click();
      await expect(page.locator("#selection-size")).toHaveAttribute(
        "aria-pressed",
        String(size === "minimized"),
      );
      for (const [state, selector] of Object.entries(states)) {
        await page.evaluate(
          (name) =>
            (
              window as unknown as { showCentre(name: string): void }
            ).showCentre(name),
          state,
        );
        await page.locator("#tab-overview").click();
        await expect(panel.locator(selector).first()).toBeVisible();
        if (state === "training")
          await expect(panel.locator(selector)).toContainText("Camel");
        if (state === "building") {
          await expect(panel.locator("#production")).toBeHidden();
          await expect(panel.locator("#production-queue")).toBeEmpty();
          await expect(panel.locator("#production-timeline")).toBeEmpty();
          await expect(panel).not.toContainText("Camel");
        }
        await expect(panel.locator("#selection-chips")).not.toContainText(
          /idle/i,
        );
        for (const view of ["overview", "details"]) {
          await page.locator("#tab-" + view).click();
          await expect(panel).toHaveAttribute("data-view", view);
          await expect(panel.locator('[title="kills"]')).toBeVisible();
          await expect(panel.locator('[title="razes"]')).toBeVisible();
          if (view === "details") {
            if (state === "unit")
              await expect(panel.locator("#selection-stats")).toBeVisible();
            if (state === "training")
              await expect(panel.locator(".tl-run")).toBeVisible();
            if (state === "mixed" || state === "villagers")
              await expect(panel.locator("#group-report")).toBeVisible();
            if (state === "buildings")
              await expect(panel.locator("#training-multi")).toBeVisible();
          }
          await expect
            .poll(() => panel.evaluate(overflow), {
              message: [state, size, view].join(" "),
            })
            .toEqual([]);
        }
      }
    }
  });
}
