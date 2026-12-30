import { expect, type Page } from "@playwright/test";

/**
 * Runs in the page: every text of `#selection` that lies on another text or is
 * cut by a box that does not scroll.
 */
export function textFaults(): string[] {
  const root = document.getElementById("selection");
  if (!root) return ["no selection panel"];
  type Box = { left: number; top: number; right: number; bottom: number };
  const boxes: (Box & { text: string; node: Element })[] = [];
  const faults: string[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const text = node.textContent?.trim();
    const element = node.parentElement;
    if (!text || !element || element.closest("select, svg")) continue;
    if (
      !element.checkVisibility({
        visibilityProperty: true,
        opacityProperty: true,
      })
    )
      continue;
    // Text that ends in dots is cut too, though its rectangles do not say so.
    const dots = getComputedStyle(element).textOverflow === "ellipsis";
    if (dots && element.scrollWidth > element.clientWidth + 1)
      faults.push(`shortened: "${text}"`);
    const range = document.createRange();
    range.selectNodeContents(node);
    for (const rect of range.getClientRects()) {
      if (rect.width < 1 || rect.height < 1) continue;
      // The line box is taller than its letters: compare the letters.
      const trim = rect.height * 0.15;
      const box = {
        left: rect.left,
        right: rect.right,
        top: rect.top + trim,
        bottom: rect.bottom - trim,
      };
      let scrolled = false;
      for (
        let parent: Element | null = element;
        parent && parent !== root.parentElement;
        parent = parent.parentElement
      ) {
        const style = getComputedStyle(parent);
        if (style.display === "inline" || style.display === "contents")
          continue;
        if (style.overflowX === "visible" && style.overflowY === "visible")
          continue;
        const frame = parent.getBoundingClientRect();
        const below = box.bottom > frame.bottom + 1;
        const above = box.top < frame.top - 1;
        const beside = box.left < frame.left - 1 || box.right > frame.right + 1;
        if (!below && !above && !beside) continue;
        scrolled =
          (!(below || above) ||
            (/auto|scroll/.test(style.overflowY) &&
              parent.scrollHeight > parent.clientHeight)) &&
          // Only the queue's timeline is meant to scroll sideways.
          (!beside || parent.id === "production-timeline");
        // A row half in view reads as cut, however far the box scrolls.
        if (
          scrolled &&
          box.top < frame.bottom - 1 &&
          box.bottom > frame.bottom + 1
        )
          faults.push(`half: "${text}" in ${parent.id || parent.className}`);
        if (!scrolled)
          faults.push(`cut: "${text}" by ${parent.id || parent.className}`);
        break;
      }
      if (!scrolled) boxes.push({ ...box, text, node: element });
    }
  }
  for (const [index, a] of boxes.entries())
    for (const b of boxes.slice(index + 1)) {
      const wide = Math.min(a.right, b.right) - Math.max(a.left, b.left);
      const high = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
      if (a.node !== b.node && wide > 1 && high > 1)
        faults.push(`overlap: "${a.text}" and "${b.text}"`);
    }
  return faults;
}

/** At each width, no text of the selection lies on another or is cut. */
export async function readable(page: Page, scrolls = false) {
  for (const width of [1920, 1600, 1440, 1280]) {
    await page.setViewportSize({ width, height: (width * 9) / 16 });
    // A line at the edge of a scrolling box may stand half in view.
    await expect
      .poll(async () =>
        (await page.evaluate(textFaults)).filter(
          (fault) => !scrolls || !fault.startsWith("half"),
        ),
      )
      .toEqual([]);
  }
}
