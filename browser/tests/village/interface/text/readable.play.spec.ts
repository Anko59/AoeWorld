import { expect } from "@playwright/test";
import { isolatedTest as test } from "../../../../server.js";
import { nativeMenu, zoomFor } from "../../fixtures/native-menu.js";

// The painted top bar is pale stone in some ages and families and dark in
// others: its small words need the figures' outline, not only their colour.
for (const [width, height] of [
  [1024, 768],
  [1366, 768],
  [1920, 1080],
] as const) {
  test(`the words under the stocks read on any stone at ${width}x${height}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height });
    await nativeMenu(page);
    const bar = await page.evaluate(() => {
      document.documentElement.dataset.themeArt = "original";
      const text = (id: string, value: string) => {
        const node = document.getElementById(id);
        if (!node) throw new Error(`${id} missing`);
        node.textContent = value;
        node.hidden = false;
      };
      for (const kind of ["wood", "food", "gold", "stone"]) {
        text(`stockpile-${kind}`, "12,345");
        text(`workers-${kind}`, "120");
      }
      text("wood-upkeep", "−35/min");
      text("food-upkeep", "−140/min");
      text("population", "125/140");
      const look = (node: Element) => {
        const { color, textShadow } = getComputedStyle(node);
        return { color, textShadow };
      };
      const counters = [...document.querySelectorAll("#top-bar .counter")];
      return counters.map((counter) => {
        const figure = counter.querySelector("b");
        if (!figure) throw new Error("A counter has no figure");
        const words = counter.querySelectorAll(
          "small, .worker-count, #food-upkeep, #wood-upkeep",
        );
        const boxes = [...counter.children]
          .map((node) => node.getBoundingClientRect())
          .filter((box) => box.width > 0 && box.top < 40);
        return {
          name: counter.id,
          figure: look(figure),
          words: [...words].map(look),
          wordSize: parseFloat(
            getComputedStyle(counter.querySelector("small") ?? counter)
              .fontSize,
          ),
          left: Math.min(...boxes.map((box) => box.left)),
          right: Math.max(...boxes.map((box) => box.right)),
        };
      });
    });
    expect(bar).toHaveLength(5);
    for (const [
      index,
      { name, figure, words, wordSize, left },
    ] of bar.entries()) {
      expect(figure.textShadow, name).not.toBe("none");
      expect(words.length, name).toBeGreaterThan(0);
      for (const word of words) {
        expect(word.textShadow, name).toBe(figure.textShadow);
        expect(word.color, name).toBe(figure.color);
      }
      if (width >= 1300) expect(wordSize, name).toBeGreaterThanOrEqual(9);
      const before = bar[index - 1];
      if (before)
        expect(left, `${before.name} runs into ${name}`).toBeGreaterThanOrEqual(
          before.right - 1,
        );
    }
  });
}

for (const [width, height] of [
  [1366, 768],
  [1200, 800],
  [1920, 1080],
] as const) {
  test(`every building's name shows whole in the bottom menu at ${width}x${height}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height });
    await nativeMenu(page);
    await page.addScriptTag({
      path: new URL("../../fixtures/selection-states.js", import.meta.url)
        .pathname,
    });
    await page.waitForFunction(() => "__h" in window);
    await page.evaluate(() =>
      (
        window as unknown as {
          __h: { trainingGroup: (count: number) => Promise<void> };
        }
      ).__h.trainingGroup(3),
    );
    await expect(page.locator(".bov-name")).toHaveCount(1);
    const cut = await page.evaluate(async (zoom) => {
      const catalog = "/interface/menu/catalog.js";
      const { buildingNames } = (await import(catalog)) as {
        buildingNames: string[];
      };
      const find = (selector: string) => {
        const node = document.querySelector<HTMLElement>(selector);
        if (!node) throw new Error(`${selector} missing`);
        return node;
      };
      const context = find("#command-context");
      const heading = find("#commands h2");
      const row = find(".bov-row");
      const name = find(".bov-name");
      const written = (node: HTMLElement) => {
        const range = document.createRange();
        range.selectNodeContents(node);
        return range.getBoundingClientRect();
      };
      // The frame's corner ornament reaches 32 px into the panel.
      const corner =
        find("#commands").getBoundingClientRect().right - 32 * zoom;
      const cut: string[] = [];
      for (const kind of [...buildingNames, "Economic buildings"]) {
        context.textContent = kind;
        if (
          written(context).right > corner + 1 ||
          context.scrollWidth > context.clientWidth + 1 ||
          heading.scrollWidth > heading.clientWidth + 1
        )
          cut.push(`command panel: ${kind}`);
        name.textContent = `${kind} ×124`;
        const text = written(name);
        const box = row.getBoundingClientRect();
        if (
          name.scrollWidth > name.clientWidth + 1 ||
          text.top < box.top - 1 ||
          text.bottom > box.bottom + 1
        )
          cut.push(`overview: ${kind}`);
      }
      return { cut, names: buildingNames.length };
    }, zoomFor(width));
    expect(cut.names).toBeGreaterThan(20);
    expect(cut.cut).toEqual([]);
  });
}
