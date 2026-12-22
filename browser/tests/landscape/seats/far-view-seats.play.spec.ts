import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("seat records and work names are read, and domain outlines close", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const rule = await page.evaluate(async () => {
    const r = await import("/navigation/landscape/seats/rules.js" as string);
    const d = await import("/navigation/landscape/seats/domain.js" as string);
    const outer = [0, 0, 20, 0, 20, 0, 20, 20, 20, 20, 0, 20, 0, 20, 0, 0];
    const hole = [5, 5, 15, 5, 15, 5, 15, 15, 15, 15, 5, 15, 5, 15, 5, 5];
    return {
      work: [23, 20, 7, 21, 15, 22, 14, 26, 1, 99].map(r.workLabel),
      rows: r.parseSeats([
        0, 5, 9, 10, 20, 68, 100, 0, 0, 0, 1, 6, 10, 30, 40, 23, 7, 8, 2, 0, 1,
        7, 11, 50, 60, -1, 0, 0, 0, 0,
      ]),
      loops: d.chainLoops(outer).length,
      points: d.chainLoops(outer)[0].length / 2,
      ringed: d.loopArea(d.chainLoops([...outer, ...hole])),
      reach: d.REACH,
    };
  });
  expect(rule.work).toEqual([
    "road",
    "bridge",
    "walls",
    "walls",
    "gate",
    "gate",
    "tower",
    "tower",
    "house",
    "works",
  ]);
  expect(rule.rows).toEqual([
    { vassal: false, building: 5, unit: 9, x: 10, y: 20, work: null },
    { vassal: true, building: 6, unit: 10, x: 30, y: 40, work: { kind: 23 } },
    { vassal: true, building: 7, unit: 11, x: 50, y: 60, work: null },
  ]);
  // Segments chain into one closed loop; a hole is subtracted from the area.
  expect(rule.loops).toBe(1);
  expect(rule.points).toBe(5);
  expect(rule.ringed).toBe(300);
  expect(rule.reach).toBe(1.5);
});
