import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";

type Box = readonly [left: number, top: number, right: number, bottom: number];
type Report = { id: number; rank: number; words: string; x: number; y: number };
type Marker = {
  text: string;
  x: number;
  y: number;
  left: boolean;
  angle: number;
  box: Box;
};

const WIDTH = 1920;
const HEIGHT = 1080;
// The top bar with its age shield, and the panels on the right.
const panels: Box[] = [
  [0, 0, 1920, 56],
  [918, 0, 1002, 92],
  [1440, 62, 1912, 232],
  [1620, 292, 1912, 680],
];
const attack = (rank: number, x: number, y: number): Report => ({
  id: rank * 10,
  rank,
  words: "Under attack",
  x,
  y,
});

/** The geometry in a bare page: seven px a letter, so no font is needed. */
async function markers(page: Page, reports: Report[]) {
  await page.route("**/reports-edges", (route) =>
    route.fulfill({ contentType: "text/html", body: "<!doctype html>" }),
  );
  await page.goto("/reports-edges");
  return page.evaluate(
    async ({ reports, panels, width, height }) => {
      const { edgeMarkers } = (await import(
        "/navigation/reports/edges.js" as string
      )) as {
        edgeMarkers: (
          reports: Report[],
          width: number,
          height: number,
          panels: Box[],
          measure: (text: string) => number,
        ) => Marker[];
      };
      return edgeMarkers(
        reports,
        width,
        height,
        panels,
        (text) => text.length * 7,
      );
    },
    { reports, panels, width: WIDTH, height: HEIGHT },
  );
}

test("pins that would cover each other are one pin with all their numbers", async ({
  page,
}) => {
  await markers(page, []);
  const ranks = await page.evaluate(async () => {
    const { joinPins } = (await import(
      "/navigation/reports/edges.js" as string
    )) as {
      joinPins: (
        reports: { rank: number; x: number; y: number }[],
      ) => { ranks: number[] }[];
    };
    return joinPins([
      { rank: 1, x: 500, y: 300 },
      { rank: 2, x: 900, y: 300 },
      { rank: 3, x: 520, y: 320 },
      { rank: 4, x: 500, y: 345 },
    ]).map((pin) => pin.ranks);
  });
  expect(ranks).toEqual([[1, 3], [2], [4]]);
});

const meet = (a: Box, b: Box) =>
  a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];

test("reports beyond one edge share a marker that names them all, below the top bar", async ({
  page,
}) => {
  const found = await markers(page, [
    attack(1, 1010, -900),
    attack(2, 940, -1400),
    { ...attack(3, 980, -2000), words: "Sighted" },
    attack(5, 900, -800),
  ]);
  expect(found).toHaveLength(1);
  expect(found[0]?.text).toBe("1, 2, 5. Under attack · 3. Sighted");
  expect(found[0]?.box[1]).toBeGreaterThanOrEqual(92);
  // Its arrow still points up, at the newest report.
  expect(found[0]?.angle).toBeCloseTo(Math.atan2(-900 - 540, 1010 - 960), 5);
});

test("reports on different sides keep their own markers, clear of every panel and each other", async ({
  page,
}) => {
  const reports = [
    attack(1, 4000, 500),
    attack(2, -900, 540),
    attack(3, 960, 3000),
    attack(4, 3000, -300),
    attack(5, -2000, -1500),
    attack(6, 2500, 400),
  ];
  const found = await markers(page, reports);
  expect(found.length).toBeGreaterThanOrEqual(5);
  const ranks = found.flatMap(({ text }) => text.match(/\d+/g) ?? []);
  expect(ranks.map(Number).sort()).toEqual([1, 2, 3, 4, 5, 6]);
  for (const [index, { text, box }] of found.entries()) {
    expect(box[0], text).toBeGreaterThanOrEqual(0);
    expect(box[2], text).toBeLessThanOrEqual(WIDTH);
    expect(box[3], text).toBeLessThanOrEqual(HEIGHT);
    for (const panel of panels) expect(meet(box, panel), text).toBe(false);
    for (const other of found.slice(index + 1))
      expect(meet(box, other.box), `${text} and ${other.text}`).toBe(false);
  }
});
