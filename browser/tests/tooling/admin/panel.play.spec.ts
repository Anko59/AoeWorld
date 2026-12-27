import { expect, type Locator, type Page } from "@playwright/test";
import { test } from "../../../server.js";
import { answers, now, provinces } from "./answers.js";

/** The admin's page on an invented match; `missing` answers do not exist, `instead` holds others. */
async function openPanel(
  page: Page,
  missing: string[] = [],
  instead: typeof answers = {},
) {
  const asked: string[] = [];
  await page.route(
    (url) => url.pathname in answers || url.pathname.startsWith("/maps/"),
    (route) => {
      const { pathname, searchParams } = new URL(route.request().url());
      asked.push(pathname);
      if (pathname.endsWith("/provinces"))
        return route.fulfill({ json: provinces });
      const answer = instead[pathname] ?? answers[pathname];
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
/** Where a thing that is on the page stands. */
async function boxOf(thing: Locator) {
  const box = await thing.boundingBox();
  if (!box) throw new Error("it is not on the page");
  return box;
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
  await page.getByRole("button", { name: "Fights", exact: true }).click();
  await expect(panel(page, "Largest fights now")).toContainText("in Midland");
  await expect(
    panel(page, "The deadliest wars").locator(".rope").first(),
  ).toHaveText("900400");
  // A view asks for what it alone needs, when it is opened.
  expect(asked).not.toContain("/admin/battles");
  await view("War");
  await expect(panel(page, "The largest battles")).toContainText(
    "Ashford beat Birkhall",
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
  await expect(
    panel(page, "Marches in vain").locator("tbody tr").first(),
  ).toHaveText(/Eastmere\s*4,325\s*12\s*1\.5\s*0\.3\s*0\.5\s*90/);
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
  const track = page.locator(".track > svg");
  const box = await boxOf(track);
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

test("a click on the map or a name shows the card of the realm", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  const { view } = await openPanel(page);
  const map = page.getByLabel("The whole world, without fog");
  const box = await boxOf(map);
  // The second realm's town stands at 280, 500 of 1024 tiles.
  const town = { x: (box.width * 280) / 1024, y: (box.height * 500) / 1024 };
  await map.click({ position: town });
  const card = page.locator(".picked");
  await expect(card).toContainText("A town in Midland");
  await expect(card).toContainText("Birkhall");
  await expect(card).toContainText("Franks, Castle Age");
  await expect(card).toContainText("played by Lowland, heavy");
  await expect(card).toContainText("killed 400, lost 900");
  await card.getByRole("button", { name: "Compare" }).click();
  await expect(page.locator(".card strong")).toContainText(["Birkhall"]);
  await view("World");
  await page
    .locator(".picked")
    .getByRole("button", { name: "Go there" })
    .click();
  await expect(page).toHaveURL(/spectate=1#x=280&y=500/);
});

test("the map without fog begins at my capital, or where I last looked", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await openPanel(page);
  await page.getByRole("button", { name: "Map without fog" }).click();
  await expect(page).toHaveURL(/spectate=1#x=100&y=500/);
  await openPanel(page);
  await page.getByLabel("The whole world, without fog").hover();
  for (let turn = 0; turn < 4; turn += 1) await page.mouse.wheel(0, -100);
  await page.getByRole("button", { name: "Map without fog" }).click();
  await expect(page).toHaveURL(/spectate=1#x=51\d&y=51\d/);
});

test("a place at sea becomes the nearest town", async ({ page }) => {
  await page.goto("/health");
  const places = await page.evaluate(async () => {
    // @ts-expect-error Served browser module.
    const { ashore } = await import("/admin/views/map.js");
    const match = {
      side: 100,
      realms: [{ tcs: [[60, 10]] }, { tcs: [[90, 90]] }],
    };
    const ground = { side: 2, ids: [0, 1, 0, 1] };
    return [ashore(match, ground, 70, 40), ashore(match, ground, 20, 20)];
  });
  expect(places).toEqual([
    [70, 40],
    [60, 10],
  ]);
});

test("the wheel comes closer and in the end opens the live map there", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await openPanel(page);
  const map = page.getByLabel("The whole world, without fog");
  await map.hover();
  for (let turn = 0; turn < 9; turn += 1) await page.mouse.wheel(0, -100);
  await expect(page).toHaveURL(/\/admin\//);
  for (let turn = 0; turn < 2; turn += 1) await page.mouse.wheel(0, -100);
  await expect(page).toHaveURL(/spectate=1#x=51\d&y=51\d/);
});

test("pacts and wars are told in words, on the timeline and on the map", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await openPanel(page);
  const story = panel(page, "What happened");
  await expect(story.locator("li")).toHaveText([
    /1:50.*Ashford went to war with Dunwick/,
    /1:20.*Birkhall and Cresmoor made a truce/,
    /0:58.*Ashford and Dunwick became allies/,
  ]);
  await expect(page.locator(".mark.alliance title")).toHaveText(
    /0:58: Ashford and Dunwick became allies/,
  );
  await expect(page.locator(".legend")).toContainText(
    "Green: truces. Blue: alliances. Black: wars that began.",
  );
  await page.getByRole("button", { name: "Pacts", exact: true }).click();
  await expect(page.locator(".map-note")).toContainText("truces in green");
});

test("only what the match has events of is promised", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await openPanel(page, [], {
    "/admin/events": () => ({
      events: [{ tick: 110 * 1200, kind: "war", id: 1, with: 4 }],
    }),
  });
  await expect(page.locator(".legend")).toContainText("wars that began");
  await expect(page.locator(".legend")).not.toContainText("truces");
  await expect(
    page.getByRole("button", { name: "Pacts", exact: true }),
  ).toHaveCount(0);
  const track = page.locator(".track > svg");
  const box = await boxOf(track);
  await track.click({ position: { x: box.width * 0.35, y: box.height / 2 } });
  await expect(panel(page, "What happened")).toContainText(
    "No new pact and no new war is recorded until 0:4",
  );
});

test("the focus stays in the panel, whatever is drawn anew", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  const { view } = await openPanel(page);
  await view("War");
  await expect(
    page.getByRole("button", { name: "War", exact: true }),
  ).toBeFocused();
  await view("Realms");
  const people = page.getByRole("button", { name: "People", exact: true });
  await people.click();
  await expect(people).toBeFocused();
  // The button that closed a card is gone with it.
  await page.locator(".card button").first().click();
  await expect(page.locator("#overseer")).toBeFocused();
});

test("with no realm to compare the charts say so", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  const { errors, view } = await openPanel(page);
  await view("Realms");
  for (let left = 4; left > 0; left -= 1) {
    await expect(page.locator(".card")).toHaveCount(left);
    await page.locator(".card button").first().click();
  }
  await expect(page.locator(".charts .nothing")).toHaveText(
    Array(4).fill("Choose a realm on the left."),
  );
  expect(errors).toEqual([]);
});

test("a thread tells its realm's name, and a click pins it", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  const { view } = await openPanel(page);
  await view("Realms");
  const threads = page.locator(".threads canvas");
  const box = await boxOf(threads);
  // Five threads: the lowest is the realm that fell.
  const lowest = { x: box.width / 2, y: box.height * 0.9 };
  await threads.hover({ position: lowest });
  await expect(page.locator(".threads .tip")).toContainText("Eastmere");
  await expect(page.locator(".threads .tip")).toContainText("click to compare");
  await threads.click({ position: lowest });
  const pinned = page.locator(".thread-name.pinned");
  await expect(pinned).toContainText(["Eastmere"]);
  await expect(pinned).toContainText(["fallen"]);
  // So few realms have room for every name, with its number.
  await expect(page.locator(".thread-name")).toHaveCount(5);
  await expect(page.locator(".thread-name").first()).toContainText("600");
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
    page.getByText("The first minute has not been told yet."),
  ).toBeVisible();
  expect(errors).toEqual([]);
});

test("a game loaded without its record claims nothing about the time before", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  const first = 100 * 1200;
  const { errors, view } = await openPanel(page, [], {
    "/admin/events": () => ({
      events: [
        { tick: first, kind: "age", id: 1, age: 3, before: true },
        { tick: first, kind: "defeat", id: 13, before: true },
        { tick: first, kind: "alliance", id: 1, with: 4, before: true },
      ],
    }),
    "/admin/encounters": () => ({ pairs: [[1, 4, 500, 0, [[11, 500]]]] }),
    "/admin/machine": () => ({
      rows: [110, 120].map((minute) => ({
        kind: "server",
        tick: minute * 1200,
        ticks_per_second: 5.5,
        units: 265_000,
        phases_us: { total: { p50_us: 175_000 }, movement: { p50_us: 90_000 } },
        rust_ai: { cpu_ms: 20 },
      })),
    }),
  });
  await expect(panel(page, "The deadliest wars")).toContainText(
    "killed by each side since 1:40",
  );
  // Its people tell when the fifth realm fell, long before the record began.
  await expect(
    page.locator(".timeline title", { hasText: "Eastmere fell at 1:0" }),
  ).toHaveCount(1);
  // An alliance from before the record holds on the map and is no news.
  await expect(page.locator(".mark")).toHaveCount(0);
  await expect(page.locator(".legend")).not.toContainText("alliances");
  await page.getByRole("button", { name: "Pacts", exact: true }).click();
  await expect(page.locator(".map-note")).toContainText("allies in blue");
  await panel(page, "The greatest realms").locator("tbody tr").first().click();
  await expect(page.locator(".picked")).toContainText(/Its pacts.*Birkhall/);
  await expect(page.locator(".picked")).toContainText("ally");
  await view("Economy");
  await expect(panel(page, "The ages")).toContainText("not recorded");
  await expect(panel(page, "The ages")).toContainText("Imperial 1");
  await view("War");
  await expect(panel(page, "How the wars burned")).toContainText("500");
  await view("Machine");
  const figures = page.locator(".figures");
  await expect(figures).toContainText("the game is behind now");
  await expect(figures).not.toContainText("held");
  await expect(panel(page, "What a tick is spent on")).toContainText("200 ms");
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

test("the admin log names both realms and dates conquests in game time", async ({
  page,
}) => {
  await page.clock.install();
  let captured = false;
  const conquests = ["manager", "seat", "king", "kingdom"].map((kind, i) => ({
    tick: 1200 + 20 * i,
    kind,
    id: 1,
    by: 4,
    x: 80,
    y: 120,
  }));
  const { view } = await openPanel(page, [], {
    "/spectate": () => ({
      ...now,
      conquest_tick_hz: 20,
      conquests: captured ? conquests : [],
    }),
  });
  await view("War");
  await expect(page.getByRole("button", { name: "Conquests" })).toHaveCount(0);
  captured = true;
  await page.clock.runFor(6_000);
  await view("Conquests");
  const events = page.locator("#conquests li");
  await expect(events).toHaveText([
    "1:00 · Birkhall killed Ashford’s manager at (80, 120)",
    "1:01 · Birkhall captured Ashford’s domain at (80, 120)",
    "1:02 · Birkhall killed Ashford’s King at (80, 120)",
    "1:03 · Birkhall took Ashford’s kingdom at (80, 120)",
  ]);
  await view("Show wars");
  await view("Conquests");
  await expect(events).toHaveCount(4);
});
