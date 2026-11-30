import { expect } from "@playwright/test";
import { test } from "../../../server.js";
import { gameAssets } from "../../game-assets.js";
import { forceWebGl } from "../backends.js";
import { openTab } from "../fixtures/cockpit-tabs.js";

test("whole-match statistics use simulation time, page the opening and subscribe by view", async ({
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
  let now = 4_800;
  await page.route("**/match/history?**", async (route) => {
    const url = new URL(route.request().url());
    requests.push(url);
    const view = url.searchParams.get("view");
    const after = url.searchParams.get("after");
    const until = Math.min(now, Number(url.searchParams.get("until") ?? now));
    const opponent = url.searchParams.get("opponent");
    const row = (start: number, tick: number, gap: boolean) => ({
      tick,
      start,
      gap: gap ? [100, 600] : null,
      gauges: Array.from(
        { length: view === "military" ? 14 : view === "territory" ? 2 : 7 },
        () => [[tick, 5]],
      ),
      ...(opponent === "2" && { encounter: [3, 1, 2, 0, 0, 1] }),
    });
    await route.fulfill({
      json: {
        world: "stats-browser-test",
        hz: 20,
        now,
        available_through: now,
        opponents: view === "military" ? [[2, "Known realm"]] : [],
        rows:
          after !== null
            ? Number(after) < until
              ? [row(Number(after), until, false)]
              : []
            : [
                row(0, 0, false),
                row(600, 700, true),
                row(until - 100, until, false),
              ],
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
  await page.getByRole("button", { name: "Beginning", exact: true }).click();
  await expect(page.locator("[data-history-range]")).toHaveText("0:00 – 4:00");
  now = 6_000;
  await expect(page.locator("[data-history-range]")).toHaveText("0:00 – 5:00");
  expect(
    requests.some(
      (url) =>
        url.searchParams.has("until") &&
        url.searchParams.get("after") === "4800",
    ),
  ).toBe(true);
  now = 24_000;
  await expect(page.locator("[data-history-range]")).toHaveText("0:00 – 20:00");
  const next = page.getByRole("button", { name: "Next", exact: true });
  await expect(next).toBeHidden();
  now = 24_040;
  await expect(next).toBeEnabled();
  now = 48_000;
  await page.getByRole("button", { name: "Whole match", exact: true }).click();
  await expect(page.locator("[data-history-range]")).toHaveText("0:00 – 40:00");
  await expect(page.locator("[data-history-status]")).toContainText("gap");
  await page.getByRole("button", { name: "Beginning", exact: true }).click();
  await expect(page.locator("[data-history-range]")).toHaveText("0:00 – 20:00");
  await page.getByRole("button", { name: "Military", exact: true }).click();
  await page.getByLabel("Opponent").selectOption("2");
  await expect(page.locator("[data-history-readings]")).toContainText(
    "4 kills",
  );
  await expect(page.getByLabel("Opponent").locator("option")).toHaveCount(2);
  await page.getByRole("button", { name: "Whole match", exact: true }).click();
  await expect
    .poll(() =>
      requests.some((url) => url.searchParams.get("after") === "48000"),
    )
    .toBe(true);
  await page.reload();
  await expect(page.locator("#connection")).toHaveText("connected");
  await expect(page.locator("[data-history-range]")).toHaveText("0:00 – 40:00");
  await page.locator("[data-collapse]").click();
  const count = requests.length;
  await page.waitForTimeout(600);
  expect(requests).toHaveLength(count);
});
