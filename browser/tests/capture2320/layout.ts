import type { Page } from "@playwright/test";

export type Frame = HTMLCanvasElement & {
  symbolLayout: {
    zoom: number;
    width: number;
    failed: number;
    boxes: { kind: string; x0: number; y0: number; x1: number; y1: number }[];
  };
};

// Audit the DOM and canvas in a single frame, independently of the renderer's
// occupancy grid. Count each pair once even when it shares several cells.
export function readLayout(page: Page) {
  return page.evaluate(() => {
    const canvas = document.querySelector<Frame>("#strategic-scene");
    if (!canvas) throw Error("No strategic canvas");
    const boxes = [...canvas.symbolLayout.boxes];
    let reports = 0,
      visible = 0;
    for (const node of document.querySelectorAll<HTMLElement>(
      ".steward-card:not([hidden])",
    )) {
      reports += Number(node.dataset.reports);
      visible++;
    }
    for (const el of document.querySelectorAll("#strategic-tokens button")) {
      const {
        left: x0,
        top: y0,
        right: x1,
        bottom: y1,
        width,
      } = el.getBoundingClientRect();
      if (width) boxes.push({ kind: el.className, x0, y0, x1, y1 });
    }
    const hits: Record<string, number> = {};
    type Box = (typeof boxes)[number];
    const cells = new Map<number, Box[]>();
    for (const a of boxes) {
      const seen = new Set<Box>();
      for (let x = Math.floor(a.x0 / 64); x * 64 < a.x1; x++) {
        for (let y = Math.floor(a.y0 / 64); y * 64 < a.y1; y++) {
          const key = x * 65536 + y;
          const bucket = cells.get(key) ?? [];
          for (const b of bucket) {
            if (seen.has(b)) continue;
            seen.add(b);
            if (a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1) {
              const pair = [a.kind, b.kind].sort().join("/");
              hits[pair] = (hits[pair] ?? 0) + 1;
            }
          }
          bucket.push(a);
          cells.set(key, bucket);
        }
      }
    }
    const kinds: Record<string, number> = {};
    for (const box of boxes) kinds[box.kind] = (kinds[box.kind] ?? 0) + 1;
    return {
      width: innerWidth,
      failed: canvas.symbolLayout.failed,
      n: boxes.length,
      kinds,
      reports,
      visible,
      hits,
      total: Object.values(hits).reduce((a, b) => a + b, 0),
    };
  });
}
