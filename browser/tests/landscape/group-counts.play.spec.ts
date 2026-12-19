import { expect } from "@playwright/test";
import { test } from "../../server.js";

const men = (x: number, y: number, count: number, owner = 1, tag = 32) =>
  Array.from({ length: count }, () => [tag, x, y, owner, 0x4191f5]).flat();

test("mixed cells keep every vote when the screen joins single-kind armies and workers", async ({
  page,
}) => {
  const values = [
    ...men(10, 10, 4, 1, 48),
    ...men(10, 10, 2, 1, 32),
    ...men(34, 10, 6, 1, 48),
    ...men(130, 10, 8, 1, 32),
    ...men(10, 10, 2, 1, 66),
    ...men(10, 10, 1, 1, 82),
    ...men(10, 10, 1, 1, 86),
    ...men(10, 70, 1, 2, 64),
    ...Array.from({ length: 20 }, (_, i) => men(i * 24, 80, 1, 3)).flat(),
  ];
  await page.route("**/groups-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<canvas></canvas>" }),
  );
  await page.goto("/groups-test");
  const markers = await page.evaluate(async (flat) => {
    // @ts-expect-error Served browser module.
    const { initUnitGroups } = await import("/navigation/landscape/groups.js");
    const groups = initUnitGroups();
    groups.update(flat, 1, 0);
    return groups.visible(
      ([x, y]: [number, number]) => [x, y],
      1500,
      1500,
      1,
      0,
      0,
      1,
      true,
      true,
    );
  }, values);
  // Workers overlapping an army join it; owners that meet share one mixed
  // symbol led by the biggest; no vote is lost: every man is counted once.
  const total = markers.reduce(
    (sum: number, group: { count: number }) => sum + group.count,
    0,
  );
  expect(total).toBe(values.length / 5);
  expect(markers).toEqual(
    expect.arrayContaining([
      expect.objectContaining({ owner: 1, count: 16, kind: 2, type: 0 }),
      expect.objectContaining({ owner: 1, count: 8, kind: 1, type: 0 }),
      expect.objectContaining({
        owner: 3,
        count: 3,
        owners: [
          expect.objectContaining({ owner: 3, count: 2 }),
          expect.objectContaining({ owner: 2, count: 1 }),
        ],
      }),
    ]),
  );
});
