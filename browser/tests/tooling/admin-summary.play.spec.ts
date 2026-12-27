import { expect } from "@playwright/test";
import { test } from "../../server.js";

const seat = (id: number, kind: string, reversals: number, spent: number) => ({
  id,
  kind,
  waste: {
    per_minute: {
      march_reversals: reversals,
      army_idle_minutes: 0.5,
      stuck_unit_minutes: 0.25,
      route_searches: 12,
      route_work: 4321,
      armies_spent: spent,
    },
  },
});

test("the admin summary shows each seat's waste and spending per game minute", async ({
  page,
}) => {
  let token = "";
  await page.route("**/admin/match", (route) => {
    token = route.request().headers()["x-aoeworld-admin-token"] ?? "";
    return route.fulfill({
      contentType: "application/json",
      body: JSON.stringify({
        tick: 1200,
        players: [seat(0, "ai", 1.5, 90.25), seat(1, "ai", 0, 0)],
      }),
    });
  });
  await page.goto("/admin.html");
  await page.getByLabel("Admin token").fill("secret");
  await page.getByRole("button", { name: "Load" }).click();
  const rows = page.locator("#waste tbody tr");
  await expect(rows).toHaveCount(2);
  await expect(page.locator("#waste thead th")).toHaveText([
    "Seat",
    "Kind",
    "Level",
    "AI",
    "Reversals / min",
    "Idle army min / min",
    "Stuck unit min / min",
    "Route searches / min",
    "Route work / min",
    "Armies spent / min",
  ]);
  const first = rows.nth(0);
  await expect(first.locator('[data-column="march_reversals"]')).toHaveText(
    "1.50",
  );
  await expect(first.locator('[data-column="route_work"]')).toHaveText("4321");
  await expect(first.locator('[data-column="armies_spent"]')).toHaveText(
    "90.25",
  );
  await expect(
    rows.nth(1).locator('[data-column="march_reversals"]'),
  ).toHaveText("0.00");
  expect(token).toBe("secret");
});

test("the admin summary shows which level and AI plays each seat", async ({
  page,
}) => {
  const played = (level: string | null, ai: string, ai_name: string) => ({
    level,
    ai,
    ai_name,
  });
  await page.route("**/admin/match", (route) =>
    route.fulfill({
      contentType: "application/json",
      body: JSON.stringify({
        players: [
          seat(0, "human", 0, 0),
          { ...seat(1, "ai", 0, 0), ...played("heavy", "made-up", "Made up") },
          { ...seat(2, "ai", 0, 0), ...played(null, "default", "Today's AI") },
        ],
      }),
    }),
  );
  await page.goto("/admin.html");
  await page.getByLabel("Admin token").fill("secret");
  await page.getByRole("button", { name: "Load" }).click();
  const rows = page.locator("#waste tbody tr");
  await expect(rows.locator('[data-column="level"]')).toHaveText([
    "-",
    "heavy",
    "-",
  ]);
  await expect(rows.locator('[data-column="ai"]')).toHaveText([
    "-",
    "Made up (made-up)",
    "Today's AI (default)",
  ]);
});

test("the admin log names both realms and dates conquests in game time", async ({
  page,
}) => {
  await page.route("**/admin/match", (route) =>
    route.fulfill({
      json: {
        players: [seat(0, "ai", 0, 0), seat(1, "human", 0, 0)],
        conquest_tick_hz: 20,
        conquests: ["manager", "seat", "king", "kingdom"].map((kind, i) => ({
          tick: 1200 + 20 * i,
          kind,
          id: 0,
          by: 1,
          x: 80,
          y: 120,
        })),
      },
    }),
  );
  await page.goto("/admin.html");
  await page.getByLabel("Admin token").fill("secret");
  const load = page.getByRole("button", { name: "Load" });
  await load.click();
  const events = page.locator("#conquests li");
  await expect(events).toHaveText([
    "1:00 · Seat 1 killed Seat 0’s manager at (80, 120)",
    "1:01 · Seat 1 captured Seat 0’s domain at (80, 120)",
    "1:02 · Seat 1 killed Seat 0’s King at (80, 120)",
    "1:03 · Seat 1 took Seat 0’s kingdom at (80, 120)",
  ]);
  await load.click();
  await expect(events).toHaveCount(4);
});
