import { expect, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { answers, provinces } from "./answers.js";

/** The admin's page on an invented match; `missing` answers do not exist. */
async function openPanel(page: Page, missing: string[] = []) {
  const asked: string[] = [];
  await page.route(
    (url) => url.pathname in answers || url.pathname.startsWith("/maps/"),
    (route) => {
      const { pathname, searchParams } = new URL(route.request().url());
      asked.push(pathname);
      if (pathname.endsWith("/provinces"))
        return route.fulfill({ json: provinces });
      const answer = answers[pathname];
      if (!answer || missing.includes(pathname))
        return route.fulfill({ status: 404 });
      return route.fulfill({ json: answer(searchParams) });
    },
  );
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto("/admin/");
  await expect(
    page.getByRole("heading", { name: "The Overseer" }),
  ).toBeVisible();
  const view = (name: string) =>
    page.getByRole("button", { name, exact: true }).click();
  return { asked, errors, view };
}
const panel = (page: Page, title: string) =>
  page.locator(".panel", { has: page.getByRole("heading", { name: title }) });

test("the admin panel shows the world, its wars, its economy, its realms and the machine", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  const { asked, errors, view } = await openPanel(page);
  await expect(page.locator(".figure").first()).toHaveText(
    /4\s*realms stand\s*1 have fallen/,
  );
  await expect(
    panel(page, "The greatest realms").locator("tbody tr").first(),
  ).toContainText("Ashford");
  await expect(panel(page, "Largest fights now")).toContainText("in Midland");
  await expect(
    panel(page, "The deadliest wars").locator(".rope").first(),
  ).toHaveText("900400");
  // A view asks for what it alone needs, when it is opened.
  expect(asked).not.toContain("/admin/battles");
  await view("War");
  await expect(panel(page, "The largest battles")).toContainText(
    "Ashford came off better than Birkhall",
  );
  await expect(panel(page, "Who kills whom")).toContainText("900");
  expect(asked).not.toContain("/admin/machine");
  await view("Economy");
  await expect(
    panel(page, "What villagers do").locator("path.area"),
  ).toHaveCount(7);
  await expect(panel(page, "The ages").locator("path.area")).toHaveCount(4);
  await view("Realms");
  await expect(page.locator(".card")).toHaveCount(4);
  await expect(page.locator(".card").nth(1)).toContainText(
    "played by Lowland, heavy",
  );
  await view("Machine");
  await expect(page.locator(".figure").first()).toContainText(
    "held until 1:41",
  );
  await expect(panel(page, "Memory").locator("path.line")).toHaveCount(2);
  const cut = await page
    .locator(".panel, .figure")
    .evaluateAll((all) =>
      all
        .filter(
          (one) =>
            one.scrollHeight > one.clientHeight + 2 ||
            one.scrollWidth > one.clientWidth + 2,
        )
        .map((one) => one.textContent),
    );
  expect(cut).toEqual([]);
  expect(errors).toEqual([]);
});

test("one moment on the timeline moves every display", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  const { view } = await openPanel(page);
  const track = page.locator(".track svg");
  const box = (await track.boundingBox())!;
  await track.click({ position: { x: box.width * 0.35, y: box.height / 2 } });
  await expect(page.locator(".moment")).toContainText("looking back");
  await expect(page.locator(".figure").first()).toContainText("0 have fallen");
  await expect(
    panel(page, "The deadliest wars").locator(".rope").first(),
  ).toHaveText("300100");
  await view("Machine");
  await expect(page.locator(".moment")).toContainText("looking back");
  await expect(page.locator(".figure").first()).toContainText("10.0");
});

test("a missing record leaves its place empty and the others whole", async ({
  page,
}) => {
  const { errors, view } = await openPanel(page, [
    "/admin/land",
    "/admin/events",
    "/admin/encounters",
    "/admin/battles",
    "/admin/minutes",
    "/admin/machine",
  ]);
  await expect(
    panel(page, "The greatest realms").locator("tbody tr"),
  ).toHaveCount(5);
  await view("War");
  await expect(panel(page, "Who kills whom")).toContainText(
    "Nobody has killed anybody yet.",
  );
  await view("Economy");
  await expect(
    panel(page, "Villagers through time").locator("path.line"),
  ).toHaveCount(5);
  await view("Machine");
  await expect(
    page.getByText("The first minute is still being measured."),
  ).toBeVisible();
  expect(errors).toEqual([]);
});

test("the hidden panel asks for nothing and holds nothing", async ({
  page,
}) => {
  await page.clock.install();
  // A page without a panel of its own, on the same server.
  await page.route("**/admin/page.js", (route) =>
    route.fulfill({
      contentType: "text/javascript",
      body: `
      import { mount } from "./panel.js";
      window.panel = mount(document.querySelector("#overseer"));
      window.panel.show();`,
    }),
  );
  const { asked } = await openPanel(page);
  const before = asked.length;
  await page.clock.runFor(6_000);
  await expect.poll(() => asked.length).toBeGreaterThan(before);
  await page.evaluate("window.panel.hide()");
  await expect(page.locator("#overseer")).toBeEmpty();
  const after = asked.length;
  await page.clock.runFor(130_000);
  expect(asked.length).toBe(after);
});
