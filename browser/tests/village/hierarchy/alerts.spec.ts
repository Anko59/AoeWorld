import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";

// #2025: herald slips, the chronicle and its bell, fed by scripted alerts.
const page_html =
  '<header id="top-bar"><nav></nav></header><div id="scene"></div>' +
  '<div id="bottom-panel" style="position:fixed;bottom:0;height:200px;width:100%"></div>';

const kinds = [
  ["ManagerAttacked", "Urgent", "General", "General Sovann is engaged"],
  ["ManagerKilled", "Urgent", "Abbot", "Retrain at a Monastery"],
  ["TownLost", "Urgent", null, "A Town Center fell"],
  ["ProvinceUngoverned", "Important", "Governor", "No Governor holds it"],
  ["OrderDone", "Report", "General", "The army arrived"],
  ["OrderRefused", "Report", "General", "No path to the place"],
] as const;

async function fixture(page: Page) {
  await page.route("**/alerts-fixture", (route) =>
    route.fulfill({ contentType: "text/html", body: page_html }),
  );
  await page.goto("/alerts-fixture");
  await page.addStyleTag({ url: "/interface/alerts/feed.css" });
  await page.evaluate(async () => {
    const source = "/interface/alerts/feed.js";
    const feed = await import(source);
    const gone: number[][] = [];
    Reflect.set(window, "gone", gone);
    feed.initAlerts((x: number, y: number) => gone.push([x, y]));
  });
}

async function alert(page: Page, id: number, ageMs = 0) {
  const [kind, urgency, role, text] = kinds[(id - 1) % kinds.length]!;
  const value = {
    id,
    kind,
    urgency,
    tick: id,
    subject: null,
    role,
    place: { tile: { x: 10 * id, y: 20 }, province: null },
    text,
  };
  await page.evaluate(
    ([news, age]) =>
      (window as unknown as { aoeAlerts(a: unknown, b: number): void }).aoeAlerts(
        news,
        age as number,
      ),
    [value, ageMs] as const,
  );
}

test("news shows as slips, the chronicle keeps everything and Go jumps", async ({
  page,
}) => {
  await fixture(page);
  await alert(page, 1, 60_000);
  await expect(page.locator("#alert-slips > div")).toHaveCount(0);
  for (let id = 2; id <= 6; id++) await alert(page, id);
  await expect(page.locator("#alert-slips > div")).toHaveCount(3);
  await expect(page.locator(".alert-older")).toContainText("2 older");
  await expect(page.locator("#alert-bell b")).toHaveText("6");

  await page.locator('#alert-slips [data-alert="6"] .alert-go').click();
  await expect(page.locator('#alert-slips [data-alert="6"]')).toHaveCount(0);
  await expect(page.locator("#alert-bell b")).toHaveText("5");
  expect(await page.evaluate(() => Reflect.get(window, "gone"))).toEqual([
    [60.5, 20.5],
  ]);

  await page.keyboard.press("F10");
  await expect(page.locator("#chronicle li")).toHaveCount(6);
  await expect(page.locator("#alert-slips > div")).toHaveCount(0);
  await expect(page.locator("#alert-bell b")).toBeHidden();
  await page.getByRole("button", { name: "Towns" }).click();
  await expect(page.locator("#chronicle li")).toHaveCount(2);
  await expect(page.locator("#chronicle li").first()).toContainText(
    "Province ungoverned",
  );
  await page.keyboard.press("F10");
  await expect(page.locator("#chronicle")).toBeHidden();
});

test("an urgent slip stays, a report slip fades, a new world starts over", async ({
  page,
}) => {
  await page.clock.install();
  await fixture(page);
  await alert(page, 1);
  await alert(page, 5);
  await expect(page.locator("#alert-slips > div")).toHaveCount(2);
  await page.clock.runFor(25_000);
  await expect(page.locator("#alert-slips > div")).toHaveCount(1);
  await expect(page.locator("#alert-slips > div")).toHaveAttribute(
    "data-urgency",
    "Urgent",
  );
  await alert(page, 1);
  await expect(page.locator("#alert-bell b")).toHaveText("1");
});
