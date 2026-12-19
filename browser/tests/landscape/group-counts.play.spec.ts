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

test("a mixed host is named by its biggest owner as the viewer sees it, with the total count", async ({
  page,
}) => {
  await page.route("**/groups-test", (route) =>
    route.fulfill({ contentType: "text/html", body: "<canvas></canvas>" }),
  );
  await page.goto("/groups-test");
  // Tag 40 is friendly (bit 8). 220 hostile men and 10 of the viewer's share a spot,
  // then 20 of the viewer's and 10 hostile men share another.
  const records = [
    ...men(100, 100, 220, 2, 32),
    ...men(100, 100, 10, 1, 40),
    ...men(1000, 100, 20, 1, 40),
    ...men(1000, 100, 10, 2, 32),
  ];
  const read = await page.evaluate(async (flat) => {
    // @ts-expect-error Served browser module.
    const { initUnitGroups } = await import("/navigation/landscape/groups.js");
    // @ts-expect-error Served browser module.
    const { drawUnits } = await import("/navigation/landscape/units.js");
    // @ts-expect-error Served browser module.
    const { createSpace } = await import("/navigation/landscape/space.js");
    const groups = initUnitGroups();
    groups.update(flat, 1, 0);
    const hosts = groups.visible(
      ([x, y]: [number, number]) => [x, y],
      1500,
      500,
      1,
      0,
      0,
      1,
      true,
      true,
    );
    const context = new OffscreenCanvas(1500, 500).getContext("2d");
    if (!context) throw new Error("Missing context");
    const labels: string[] = [];
    const fill = context.fillText.bind(context);
    context.fillText = (text, x, y) => {
      labels.push(text);
      fill(text, x, y);
    };
    const space = createSpace();
    space.clear(1500, 500);
    drawUnits(
      context,
      hosts,
      ([x, y]: [number, number]) => [x, y],
      1500,
      500,
      1,
      space,
      () => null,
    );
    return {
      hosts: hosts.map(
        (h: { owner: number; friendly: boolean; count: number }) => [
          h.owner,
          h.friendly,
          h.count,
        ],
      ),
      labels: labels.filter((text) => text.includes("host")),
    };
  }, records);
  expect(read.hosts).toEqual(
    expect.arrayContaining([
      [2, false, 230],
      [1, true, 30],
    ]),
  );
  expect(read.labels).toEqual(
    expect.arrayContaining(["Hostile host · 230", "Your host · 30"]),
  );
});
