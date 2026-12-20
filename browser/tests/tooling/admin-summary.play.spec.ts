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
