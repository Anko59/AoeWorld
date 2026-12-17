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
    if (
      root.hasAttribute("data-minimized") &&
      [...node.childNodes].some(
        (child) => child.nodeType === 3 && child.textContent?.trim(),
      ) &&
      parseFloat(style.fontSize) < 11
    )
      problems.push(name + " small text");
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
        const chips = panel.locator("#selection-chips");
        await expect(chips).not.toContainText(/87 idle/i);
        if (state === "mixed") {
          await expect(chips).toContainText("1 idle");
          await expect(chips).toContainText("Attacking");
          await expect(chips).toContainText("Aggressive");
        }
        if (state === "ranger")
          await expect(panel.locator("#ranger-chain .art-icon")).toHaveCount(3);
        if (state === "training" || state === "building") {
          await expect(page.locator("#train-camel-rider")).toBeEnabled();
          await expect(panel.locator("#building-hp")).toHaveText(
            "1400 / 1500 HP",
          );
        }
        if (state === "training") {
          await expect(panel.locator("#current-progress")).toBeVisible();
          await expect(panel.locator("#current-progress")).toHaveJSProperty(
            "value",
            33,
          );
          await expect(panel.locator("#production-left")).toHaveText(
            "0:20 left",
          );
          await expect(panel.locator("#production-length")).toHaveText(
            "queue ends 1:20",
          );
        }
        for (const view of ["overview", "details"]) {
          await page.locator("#tab-" + view).click();
          await expect(panel).toHaveAttribute("data-view", view);
          await expect(panel.locator('[title="kills"]')).toBeVisible();
          await expect(panel.locator('[title="razes"]')).toBeVisible();
          await expect(panel.locator('[title="kills"] b')).toHaveText(
            ["building", "training", "buildings"].includes(state) ? "0" : "6",
          );
          if (state === "unit") {
            const polygon = panel.locator(".seal-fill");
            await expect(polygon).toBeVisible();
            expect(
              await polygon.evaluate(
                (node) => new Set(node.getAttribute("points")?.split(" ")).size,
              ),
            ).toBeGreaterThan(3);
          }
          if (view === "details") {
            if (state === "mixed") {
              await expect(panel.locator('[title="taken"] b')).toHaveText(
                "1.68k",
              );
              await expect(panel.locator('[title="value"] b')).toHaveText(
                "540",
              );
            }
            if (state === "unit") {
              const stats = panel.locator("#selection-stats");
              await expect(stats).toContainText("14 (10+4)");
              await expect(stats).toContainText("1214");
              await expect(stats).toContainText("6:40");
              await expect(stats.locator(".victims .art-icon")).toHaveCount(4);
            }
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

for (const state of [
  "governor",
  "garrison",
  "scout",
  "enemyCastle",
  "enemyUnit",
  "blocked",
  "short",
]) {
  test(`selection regression: ${state}`, async ({ page }) => {
    await page.setViewportSize({ width: 1366, height: 768 });
    await nativeMenu(page);
    await page.addScriptTag({
      path: new URL("./states.js", import.meta.url).pathname,
    });
    await page.waitForFunction(() => "showCentre" in window);
    await page.evaluate((name) => {
      const board = window as unknown as { showCentre(name: string): void };
      board.showCentre("unit");
      board.showCentre(name);
    }, state);
    const panel = page.locator("#selection");
    if (state === "governor" || state === "garrison") {
      await page.locator("#selection-size").click();
      if (state === "governor") {
        expect(
          await panel.locator("#selection-content").evaluate((sheet) => {
            const bounds = sheet.getBoundingClientRect();
            const orders = sheet.querySelector("#governor-orders");
            if (!orders) throw new Error("Missing Governor orders");
            return orders.getBoundingClientRect().bottom <= bounds.bottom;
          }),
        ).toBe(true);
        await expect(panel.locator("#governor-status")).toBeInViewport();
        await panel.locator("#governor-focus-select").click({ trial: true });
        await panel.locator("#governor-release").click({ trial: true });
      } else {
        await expect(panel.locator("#garrison-count")).toHaveText("0 / 15");
      }
      expect(await panel.evaluate(overflow)).toEqual([]);
      return;
    }
    await page.locator("#tab-details").click();
    if (state === "scout") {
      await expect(panel.locator("#selection-stats")).toContainText(
        "vs monks+6",
      );
      return;
    }
    if (state.startsWith("enemy")) {
      const stats = panel.locator("#selection-stats");
      await expect(stats).toBeVisible();
      await expect(stats).toContainText(
        state === "enemyCastle" ? "1400/1500" : "118/160",
      );
      await expect(stats).not.toContainText("Cost");
      const record = panel.locator("#selection-record");
      const kills = record.locator('[title="kills"] b');
      const razes = record.locator('[title="razes"] b');
      await expect(kills).toBeVisible();
      await expect(kills).toHaveText("3");
      await expect(razes).toBeVisible();
      await expect(razes).toHaveText("2");
      if (state === "enemyCastle")
        await expect(panel.locator("#building-hp")).toBeVisible();
      return;
    }
    const runs = panel.locator(".tl-run");
    await expect(runs).toHaveCount(2);
    for (const run of await runs.all())
      expect(
        await run.evaluate((node) => {
          const box = node.getBoundingClientRect();
          return node.contains(
            document.elementFromPoint(box.x + 18, box.y + 18),
          );
        }),
      ).toBe(true);
  });
}
