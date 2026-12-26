import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { type Board, army, board, of, steward } from "./kingdom.js";

test("seat records and work names are read, and domain outlines close", async ({
  page,
}) => {
  await page.goto("/diagnostics.html");
  const rule = await page.evaluate(async () => {
    const r = await import("/navigation/landscape/seats/rules.js" as string);
    const d = await import(
      "/navigation/landscape/holdings/outline.js" as string
    );
    const outer = [
      [0, 0, 20, 0],
      [20, 10, 20, 20],
      [20, 20, 0, 20],
      [20, 0, 20, 10],
      [0, 20, 0, 0],
    ];
    const hole = [
      [5, 5, 15, 5],
      [15, 5, 15, 15],
      [15, 15, 5, 15],
      [5, 15, 5, 5],
    ];
    return {
      work: [23, 20, 7, 21, 15, 22, 14, 26, 1, 99].map(r.workLabel),
      rows: r.parseSeats([
        0, 5, 9, 10, 20, 68, 100, 0, 0, 0, 1, 6, 10, 30, 40, 23, 7, 8, 2, 0, 1,
        7, 11, 50, 60, -1, 0, 0, 0, 1, 2, 6, 12, 30, 40, 4, 90, 80, 70, 1,
      ]),
      loops: d.chainLoops([...outer, ...hole]).length,
      points: d.chainLoops(outer)[0].length,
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
  const row = { selected: false, work: null };
  expect(rule.rows).toEqual([
    { ...row, role: "Steward", building: 5, unit: 9, x: 10, y: 20 },
    {
      ...row,
      role: "Vassal",
      building: 6,
      unit: 10,
      x: 30,
      y: 40,
      work: { kind: 23 },
    },
    {
      ...row,
      role: "Vassal",
      building: 7,
      unit: 11,
      x: 50,
      y: 60,
      selected: true,
    },
    // A Governor's last number is stone, not the selection.
    {
      ...row,
      role: "Governor",
      building: 6,
      unit: 12,
      x: 30,
      y: 40,
      stewards: 4,
      income: [90, 80, 70, 1],
    },
  ]);
  // Segments chain into closed loops of corners: a border and its hole.
  expect(rule.loops).toBe(2);
  expect(rule.points).toBe(5);
});

test("the selected manager's domain is painted on the far view, and the ground outside it stays bare", async ({
  page,
}) => {
  await page.route("**/seats-test", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<link rel="stylesheet" href="/interface/game.css"><canvas id="scene" style="width:1280px;height:720px"></canvas>',
    }),
  );
  await page.goto("/seats-test");
  const [inside, outside] = await page.evaluate(async () => {
    const { initStrategic } = await import(
      "/navigation/strategic.js" as string
    );
    const strategic = initStrategic(
      { disabled: true, canvas: document.createElement("canvas"), revision: 0 },
      { records: () => [], revision: () => 1 },
    );
    // The domain of unit 9, a square of 20 tiles, as unordered boundary runs.
    const edges = [490, 490, 510, 490, 490, 510, 510, 510];
    for (let y = 509; y >= 490; y--)
      edges.push(510, y, 510, y + 1, 490, y, 490, y + 1);
    strategic.zone(9, new Int32Array(edges));
    strategic.seats([0, 5, 9, 500, 500, 68, 100, 0, 0, 1]);
    strategic.frame([8000, 8000, 500, 500, 1280, 720, 0.04, 1]);
    const context = document
      .querySelector<HTMLCanvasElement>("#strategic-scene")
      ?.getContext("2d");
    // The pixel of a tile: 2.56 px across and 1.28 px down for each one.
    return [
      [508, 492],
      [560, 440],
    ].map(([x = 0, y = 0]) =>
      Array.from(
        context?.getImageData(
          Math.round(640 + 2.56 * (x - y)),
          Math.round(360 + 1.28 * (x + y - 1000)),
          1,
          1,
        ).data ?? [],
      ),
    );
  });
  await expect(page.locator("#strategic-scene")).toHaveAttribute(
    "data-domains",
    "1",
  );
  // The fill is gold, red well above blue; bare ground is neither.
  const gold = (pixel: number[] = []) => (pixel[0] ?? 0) - (pixel[2] ?? 0);
  expect(gold(inside)).toBeGreaterThan(25);
  expect(gold(outside)).toBeLessThan(10);
});

test("managers wear their card alone and one card with a count per role when they stand close", async ({
  page,
}) => {
  const seats = [
    ...[1, 90, 91, 4060, 4000, 23, 0, 0, 1, 0], // a Vassal building a road
    ...[2, 1, 95, 4000, 4000, 3, 60, 30, 10, 0], // a Governor beside a Steward
  ];
  // The first Steward's men: two on food, one on gold, one idle, one building.
  const workers = [0, 0, 2, -1, -1].flatMap((job, i) => [
    ...[200 + i, 5001, job, i === 3 ? 1 : 0, -1],
  ]);
  const look = await board(page, {
    seats,
    workers,
    castles: [
      ...steward(1, 4000, 4000),
      ...steward(2, 4040, 4060),
      ...steward(3, 3970, 4010),
    ],
    armies: army(7, 4000, 3960),
  });
  await look({ zoom: 0.003 });
  const group = page.locator(".manager-group");
  await expect(group).toHaveCount(1);
  await expect(group).toHaveText(
    "1 Governor3 Stewards1 General1 Vassal75 workers, 1 idle",
  );
  await expect(group).toHaveAccessibleName(
    /food 2 · wood 0 · gold 1 · stone 0/,
  );
  await expect(group.locator(".sc-jobs i").first()).toBeVisible();
  await expect(page.locator(".steward-card, .army-token")).toHaveCount(0);
  // A click on a group goes to its ground instead of selecting one of them.
  const click = await group.evaluate((node) => {
    const { board } = window as unknown as { board: Board };
    const box = node.getBoundingClientRect();
    const at = [box.x + box.width / 2, box.y + box.height / 2] as const;
    return [board.entity(...at), board.pick(...at)];
  });
  expect(click[0]).toBeNaN();
  expect(click[1]).not.toBeNull();

  const close = await look({ zoom: 0.09 });
  expect(of(close, "managers")).toHaveLength(5);
  // Governor and Steward share a Town Center: one card, and a click selects it.
  await expect(group).toHaveText("1 Governor1 Steward25 workers, 1 idle");
  const both = await group.evaluate((node) => {
    const box = node.getBoundingClientRect();
    return (window as unknown as { board: Board }).board.entity(
      box.x + box.width / 2,
      box.y + box.height / 2,
    );
  });
  expect(both).toBe(-2);
  await expect(page.locator(".steward-card")).toHaveCount(3);
  await expect(page.locator(".steward-card", { hasText: "road" })).toHaveCount(
    1,
  );
  await expect(page.locator(".army-token")).toContainText("42");
});

test("a Governor wears a card with the province's Stewards and income, on foot too", async ({
  page,
}) => {
  const seats = [
    ...[2, 6, 12, 3900, 4000, 4, 90, 80, 70, 60],
    ...[2, -1, 13, 4100, 4000, -1, 0, 0, 0, 0],
  ];
  const look = await board(page, { seats });
  expect(of(await look({ zoom: 0.05 }), "managers")).toHaveLength(2);
  const cards = page.locator(".steward-card");
  await expect(cards).toHaveText(["Governor4 Stewards", "Governoron the way"]);
  await expect(cards.first()).toHaveAccessibleName(/food 90 · wood 80/);
  const ids = await cards.evaluateAll((nodes) =>
    nodes.map((node) => {
      const box = node.getBoundingClientRect();
      return (window as unknown as { board: Board }).board.entity(
        box.x + box.width / 2,
        box.y + box.height / 2,
      );
    }),
  );
  expect(ids).toEqual([-7, 13]);
});

test("a Steward on foot wears a card and is counted with the managers beside him", async ({
  page,
}) => {
  const seats = [
    ...[0, -1, 14, 4000, 4000, -1, 0, 0, 0, 0],
    ...[2, -1, 13, 4100, 4000, -1, 0, 0, 0, 0],
  ];
  const look = await board(page, { seats });
  expect(of(await look({ zoom: 0.05 }), "managers")).toHaveLength(2);
  const card = page.locator(".steward-card", { hasText: "Steward" });
  await expect(card).toHaveText("Stewardon the way");
  const id = await card.evaluate((node) => {
    const box = node.getBoundingClientRect();
    return (window as unknown as { board: Board }).board.entity(
      box.x + box.width / 2,
      box.y + box.height / 2,
    );
  });
  expect(id).toBe(14);
  await look({ zoom: 0.004 });
  await expect(page.locator(".manager-group")).toContainText(
    "1 Governor1 Steward",
  );
});

test("every manager card shows its whole text, clear of its bar", async ({
  page,
}) => {
  const centre = (id: number, x: number, y: number, men: number) => {
    const row = steward(id, x, y);
    return [...row.slice(0, 5), men, men, 0];
  };
  // Every second man is on food, the others are idle.
  const crew = (seat: number, first: number) =>
    Array.from({ length: 240 }, (_, i) => {
      const idle = i % 2;
      return [first + i, seat, idle ? -1 : 0, idle, -1];
    }).flat();
  const seats = [
    ...[1, 90, 91, 4060, 3900, 19, 0, 0, 1, 0], // the longest name of a work
    ...[2, 6, 12, 3900, 4000, 12, 90, 80, 70, 60],
    ...[2, -1, 13, 4100, 4000, -1, 0, 0, 0, 0],
    ...[0, -1, 14, 3950, 4130, -1, 0, 0, 0, 0],
  ];
  const look = await board(page, {
    seats,
    castles: [...centre(1, 4000, 4000, 1138), ...centre(2, 4040, 4100, 1138)],
    workers: [...crew(5001, 1000), ...crew(5002, 2000)],
    armies: army(7, 4000, 3900),
  });
  // What sticks out of the free part of each card, in CSS px.
  const cut = () =>
    page
      .locator(".steward-card, .manager-group, .army-token")
      .evaluateAll((cards) =>
        cards.flatMap((card) => {
          const box = card.getBoundingClientRect();
          const bar = card.querySelector(".sc-jobs")?.getBoundingClientRect();
          return [...card.querySelectorAll("b, small")]
            .filter((line) => {
              const range = document.createRange();
              range.selectNodeContents(line);
              const text = range.getBoundingClientRect();
              return (
                text.left < box.left ||
                text.right > box.right ||
                text.top < box.top ||
                text.bottom > (bar?.top ?? box.bottom)
              );
            })
            .map((line) => `${card.textContent}: ${line.textContent}`);
        }),
      );
  await look({ zoom: 0.05 });
  const lone = page.locator(".steward-card", { hasText: "1138 workers" });
  await expect(lone.first()).toContainText("120 idle");
  await expect(
    page.locator(".steward-card", { hasText: "siege workshop" }),
  ).toHaveCount(1);
  expect(await cut()).toEqual([]);
  await look({ zoom: 0.002 });
  await expect(page.locator(".manager-group")).toContainText(
    "2,276 workers, 240 idle",
  );
  expect(await cut()).toEqual([]);
});
