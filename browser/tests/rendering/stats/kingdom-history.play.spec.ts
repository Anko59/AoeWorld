import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { forceWebGl } from "../backends.js";
import { openTab } from "../fixtures/cockpit-tabs.js";

test("statistics use simulation time, change windows and zoom across views", async ({
  page,
  request,
}) => {
  test.setTimeout(60_000);
  expect(
    (await request.post("/maps/reset?scenario=general-army")).status(),
  ).toBe(204);
  expect((await request.get("/match/history?view=military")).status()).toBe(
    401,
  );
  await forceWebGl(page);
  await gameAssets(page);
  const requests: URL[] = [];
  const minute = 60 * 20;
  let now = 90 * minute;
  await page.route("**/match/history?**", async (route) => {
    const url = new URL(route.request().url());
    requests.push(url);
    const view = url.searchParams.get("view");
    const after = url.searchParams.get("after");
    const recent = url.searchParams.get("recent");
    const liveFrom =
      recent === null
        ? 0
        : Math.max(0, now - Math.min(1200, Number(recent)) * 20);
    const from = Math.max(
      Number(url.searchParams.get("from") ?? liveFrom),
      after === null ? 0 : Number(after) + 1,
    );
    const until = Math.min(now, Number(url.searchParams.get("until") ?? now));
    const opponent = url.searchParams.get("opponent");
    const rows = [];
    for (let tick = 0; tick <= until; tick += minute) {
      if (tick < from || (tick > 70 * minute && tick < 75 * minute)) continue;
      const start = Math.max(0, tick - minute);
      rows.push({
        tick,
        start,
        gap: tick === 75 * minute ? [70 * minute, start] : null,
        gauges: Array.from(
          { length: view === "military" ? 14 : view === "territory" ? 2 : 7 },
          () => [[tick, 5]],
        ),
        ...(opponent === "2" && { encounter: [3, 1, 2, 0, 0, 1] }),
      });
    }
    await route.fulfill({
      json: {
        world: "stats-browser-test",
        hz: 20,
        now,
        available_through: now,
        opponents: view === "military" ? [[2, "Known realm"]] : [],
        rows,
      },
    });
  });
  await page.goto("/?play=1#x=110&y=128&zoom=.04");
  await expect(page.locator("#connection")).toHaveText("connected");
  expect(requests).toHaveLength(0);
  const token = await page.evaluate(() =>
    localStorage.getItem("aoeworld.resume-token"),
  );
  expect(token).toMatch(/^[0-9a-f]{48}$/);
  if (!token) throw new Error("The connected seat has no resume token");
  const headers = { "X-AoeWorld-Controller-Token": token };
  expect(
    (
      await request.post("/match/pause", { headers, data: { paused: true } })
    ).ok(),
  ).toBe(true);
  const actual = async () => {
    const response = await request.get(
      "/match/history?view=military&opponent=1",
      { headers },
    );
    expect(response.ok()).toBe(true);
    return response.json();
  };
  const read = await actual();
  expect(read.opponents).toEqual([]);
  expect(read.rows.length).toBeGreaterThan(0);
  for (const row of read.rows) {
    expect(row.gauges).toHaveLength(14);
    expect(row).not.toHaveProperty("encounter");
    expect(row).not.toHaveProperty("rate");
  }
  expect((await actual()).now).toBe(read.now);
  await openTab(page, "stats");
  const range = page.locator("[data-history-range]");
  const windowSize = page.getByLabel("Window size");
  const reset = page.getByRole("button", { name: "Reset zoom" });
  await expect(range).toHaveText("0:00 – 1:30:00");
  await expect(windowSize.locator("option")).toHaveText([
    "Last 2 minutes",
    "Last 5 minutes",
    "Last 10 minutes",
    "Last 20 minutes",
    "Last 60 minutes",
    "All time",
  ]);
  await expect(
    page.getByRole("button", {
      name: /^(Beginning|Whole match|Recent|Previous|Next)$/,
    }),
  ).toHaveCount(0);
  await expect(page.getByLabel("Match cursor")).toHaveCount(0);
  await expect(
    page.locator("[data-history-cursor], [data-history-pages]"),
  ).toHaveCount(0);
  const drawer = page.locator("#cockpit-details");
  const wide = await drawer.boundingBox();
  expect(wide?.width).toBeGreaterThan(600);
  await page.setViewportSize({ width: 540, height: 720 });
  await expect
    .poll(async () => (await drawer.boundingBox())?.width ?? Infinity)
    .toBeLessThan(480);
  await page.setViewportSize({ width: 1280, height: 720 });

  await windowSize.selectOption("60");
  await expect(range).toHaveText("30:00 – 1:30:00");
  await expect(page.locator("[data-history-status]")).toContainText("gap");
  await windowSize.selectOption("5");
  await expect(range).toHaveText("1:25:00 – 1:30:00");
  await expect(reset).toBeDisabled();
  now += minute;
  await expect(range).toHaveText("1:26:00 – 1:31:00");
  await expect
    .poll(() =>
      requests.some(
        (url) => url.searchParams.get("after") === String(90 * minute),
      ),
    )
    .toBe(true);

  await windowSize.selectOption("20");
  await expect(range).toHaveText("1:11:00 – 1:31:00");
  const box = await page.getByLabel("Stockpile over time").boundingBox();
  if (!box) throw new Error("Stockpile chart is missing");
  const x = (fraction: number) => box.x + 37 + (box.width - 46) * fraction;
  await page.mouse.move(x(0.75), box.y + 40);
  await page.mouse.down();
  await page.mouse.move(x(0.25), box.y + 40, { steps: 4 });
  await page.mouse.up();
  await expect(reset).toBeEnabled();
  await expect
    .poll(() =>
      requests.some((url) => {
        const until = Number(url.searchParams.get("until"));
        const from = Number(url.searchParams.get("from"));
        return (
          Math.abs(from - 76 * minute) <= 20 &&
          Math.abs(until - 86 * minute) <= 20
        );
      }),
    )
    .toBe(true);
  const zoomed = await range.textContent();
  if (!zoomed) throw new Error("Missing zoom interval");
  expect(zoomed).not.toBe("1:11:00 – 1:31:00");

  await page.getByRole("button", { name: "Military", exact: true }).click();
  await page.getByLabel("Opponent").selectOption("2");
  await expect(page.locator("[data-history-readings]")).toContainText(
    "4 kills",
  );
  await expect(range).toHaveText(zoomed);
  await expect(page.getByLabel("Opponent").locator("option")).toHaveCount(2);
  now += 61 * minute;
  const beforeShortReset = requests.length;
  await reset.click();
  await expect(range).toHaveText("2:12:00 – 2:32:00");
  await expect(windowSize).toHaveValue("20");
  await expect(reset).toBeDisabled();
  await expect
    .poll(() =>
      requests
        .slice(beforeShortReset)
        .some(
          (url) =>
            url.searchParams.get("recent") === "1200" ||
            url.searchParams.get("from") === String(132 * minute),
        ),
    )
    .toBe(true);

  await windowSize.selectOption("60");
  await expect(range).toHaveText("1:32:00 – 2:32:00");
  await page.getByRole("button", { name: "Zoom in" }).click();
  await expect(reset).toBeEnabled();
  now += 60 * minute;
  const beforeLongReset = requests.length;
  await reset.click();
  await expect(range).toHaveText("2:32:00 – 3:32:00");
  await expect
    .poll(() =>
      requests
        .slice(beforeLongReset)
        .some(
          (url) =>
            url.searchParams.get("from") === String(152 * minute) &&
            !url.searchParams.has("until"),
        ),
    )
    .toBe(true);

  await page.getByRole("button", { name: "Zoom in" }).click();
  await expect(reset).toBeEnabled();
  await windowSize.selectOption("all");
  await expect(range).toHaveText("0:00 – 3:32:00");
  await expect(reset).toBeDisabled();

  const samples = await page.evaluate(async () => {
    const path = "/navigation/cockpit/history.js";
    const { historyPoints } = await import(path);
    const rows = [
      { points: [[0, 0]] },
      {
        points: [
          [1, 200],
          [2, 100],
        ],
      },
      { points: [[3, 0]] },
      { points: [[5, 80]] },
      { points: [[6, null]] },
      { points: [[7, 40]] },
    ];
    return [true, false].map((smooth) =>
      historyPoints(
        rows,
        (row: (typeof rows)[number]) => row.points,
        { from: 0, gaps: [[3, 5]] },
        smooth,
      ),
    );
  });
  const expected = [
    [0, 0, true],
    [2, 50, false],
    [3, 0, false],
    [5, 80, true],
    [6, null, false],
    [7, 40, true],
  ];
  expect(samples[0]).toEqual(expected);
  expect(samples[1]).toEqual([
    expected[0],
    [2, 100, false],
    ...expected.slice(2),
  ]);

  // A steady economy delivers 10 wood per 100-tick sample on average, but in
  // loads, so single samples read 0, 240 or 480 wood per minute.
  const settled = await page.evaluate(async () => {
    const path = "/navigation/cockpit/history.js";
    const { averageRates } = await import(path);
    const loads = [0, 40, 0, 0, 20, 0, 0, 0, 40, 0, 0, 20];
    const rows: Record<string, unknown>[] = [];
    let tick = 0;
    for (let i = 0; i < 60; i++) {
      const length = i === 59 ? 10 : 100;
      const amount = i === 59 ? 1 : (loads[i % loads.length] ?? 0);
      rows.push({
        start: tick,
        tick: tick + length,
        rate: [0, (amount * 1200) / length, 0, 0],
        productivity: [0, (amount * 1200) / (50 * length), 0, 0],
        span: [length, 50 * length],
      });
      tick += length;
    }
    const raw = rows.map((row) => (row.rate as number[])[1] ?? 0);
    const averaged = averageRates(rows, 20).map(
      (row: { average: { rate?: number[] } }) => row.average.rate?.[1] ?? 0,
    );
    // 50 villagers: villager-ticks are 50 times the elapsed ticks.
    const perVillager = rows.map(
      (row) => (row.average as { productivity: number[] }).productivity[1] ?? 0,
    );
    return {
      raw: raw.slice(12),
      averaged: averaged.slice(12),
      perVillager: perVillager.slice(12),
    };
  });
  const steady = 120; // 10 wood per 100 ticks, per minute
  expect(Math.max(...settled.raw) - Math.min(...settled.raw)).toBeGreaterThan(
    steady,
  );
  for (const value of settled.averaged) {
    expect(Math.abs(value - steady) / steady).toBeLessThan(0.12);
  }
  for (const value of settled.perVillager) {
    expect(Math.abs(value - steady / 50) / (steady / 50)).toBeLessThan(0.12);
  }

  await page.reload();
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect(range).toHaveText("0:00 – 3:32:00");
  await page.locator("[data-collapse]").click();
  const count = requests.length;
  await page.waitForTimeout(900);
  expect(requests).toHaveLength(count);
});
