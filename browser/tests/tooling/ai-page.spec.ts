import { readFile } from "node:fs/promises";
import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";
import { awkwardResults } from "./ai-page-results.js";

// The AI tournament's page (docs/site.md), from its sources and without a
// server: on a phone no text may lie on another or leave the screen.
const files = new URL(
  "../../../crates/harness/src/site/tournament/page/",
  import.meta.url,
);
const site = "http://localhost:4173/";
const CREDIT =
  "Potential biome v0.2 by Tomislav Hengl (Zenodo 3526620), CC BY-SA 4.0";
const types: Record<string, string> = {
  html: "text/html",
  js: "text/javascript",
  css: "text/css",
};

type Results = ReturnType<typeof awkwardResults>;

async function serve(page: Page, results: Results) {
  await page.route("**/*", async (route) => {
    const url = route.request().url();
    if (!url.startsWith(site)) return route.abort();
    const name = url.slice(site.length).replace(/#.*$/, "").replace("ai/", "");
    if (name === "results.json") return route.fulfill({ json: results });
    if (name === "index.html")
      return route.fulfill({ contentType: "text/html", body: await first() });
    const contentType = types[name.split(".").at(-1) ?? ""];
    if (!contentType) return route.abort();
    const shared = name === "site.css" || name === "face.js";
    const from = shared ? `../../look/${name}` : name;
    const text = await readFile(new URL(from, files), "utf8");
    return route.fulfill({
      contentType,
      body: text.replace(
        "{{NAV}}",
        '<nav class="site"><a href="./">Delivery</a><a href="ai.html">AI tournament</a></nav>',
      ),
    });
  });
}

/** The band of the first page, with the places the site build leaves for the game. */
async function first() {
  const rust = await readFile(new URL("../../pages/today.rs", files), "utf8");
  const face = /const FACE: &str = r#"(.*?)"#;/s.exec(rust)?.[1];
  return `<!doctype html><meta charset="utf-8"><link rel="stylesheet" href="site.css">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <header class="masthead"><div><nav class="site"></nav><h1>Are we getting better?</h1>
    <p class="lede">The work is down 60%.</p>${face}</div></header><main></main>`;
}

async function open(page: Page, results: Results) {
  await serve(page, results);
  await page.goto(`${site}ai.html`);
  await expect(page.locator("#tabs a")).toHaveCount(6);
}

/** Pairs of texts that overlap, and texts that leave the screen or their drawing. */
const faults = (page: Page) =>
  page.evaluate(() => {
    type Box = {
      node: Node;
      text: string;
      l: number;
      t: number;
      r: number;
      b: number;
    };
    const boxes: Box[] = [];
    const found: string[] = [];
    const walker = document.createTreeWalker(
      document.body,
      NodeFilter.SHOW_TEXT,
    );
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const parent = node.parentElement;
      const text = node.textContent?.trim();
      if (!parent || !text) continue;
      if (!parent.checkVisibility({ visibilityProperty: true })) continue;
      // The headings a phone hides stay for screen readers; tabs scroll sideways.
      if (parent.closest("title, option, script, noscript")) continue;
      const range = document.createRange();
      range.selectNodeContents(node);
      for (const rect of range.getClientRects()) {
        const box = {
          node,
          text,
          l: rect.left,
          t: rect.top,
          r: rect.right,
          b: rect.bottom,
        };
        const edge = parent.closest("svg")?.getBoundingClientRect();
        const right = edge?.right ?? document.documentElement.clientWidth;
        for (let up: Element | null = parent; up; up = up.parentElement) {
          if (
            getComputedStyle(up).overflow === "visible" ||
            up.tagName === "svg"
          )
            continue;
          const clip = up.getBoundingClientRect();
          // A box may shorten a text on purpose only where it says so (.clamp).
          const hides =
            rect.left < clip.left - 1 || rect.right > clip.right + 1;
          if (hides && !parent.closest(".tabs, .clamp, thead"))
            found.push(`cut off: ${text.slice(0, 50)}`);
          box.l = Math.max(box.l, clip.left);
          box.t = Math.max(box.t, clip.top);
          box.r = Math.min(box.r, clip.right);
          box.b = Math.min(box.b, clip.bottom);
        }
        if (box.r - box.l < 2 || box.b - box.t < 2) continue;
        if (!parent.closest(".tabs") && (box.r > right + 1 || box.l < -1))
          found.push(`cut off: ${text.slice(0, 50)}`);
        boxes.push(box);
      }
    }
    boxes.forEach((a, i) => {
      for (const b of boxes.slice(i + 1)) {
        // A shortened paragraph reports its last line twice.
        if (a.node === b.node) continue;
        const wide = Math.min(a.r, b.r) - Math.max(a.l, b.l);
        const high = Math.min(a.b, b.b) - Math.max(a.t, b.t);
        // Line boxes touch: only a real overlap counts.
        if (wide > 2 && high > 4)
          found.push(`${a.text.slice(0, 50)} | ${b.text.slice(0, 50)}`);
      }
    });
    if (document.documentElement.scrollWidth > innerWidth)
      found.push("the page is wider than the screen");
    return found;
  });

const views = [
  "",
  "workshop",
  "families",
  "agents",
  "finals",
  "games",
  "ai/r1_1",
];

for (const width of [375, 768, 1440])
  test(`no text of the AI tournament page overlaps or is cut off at ${width} px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    const results = awkwardResults();
    // Some are measured and some not: the widest the ranking gets.
    for (const one of results.ais.slice(0, 3))
      Object.assign(one, { server_load: 1.3, server_load_per_unit: 1.12 });
    await open(page, results);
    const found: Record<string, string[]> = {};
    for (const view of views) {
      await page.evaluate((to) => {
        location.hash = `#/${to}`;
      }, view);
      await expect(page.locator("#view section").first()).toBeVisible();
      // Charts are drawn once they know their width.
      for (const plot of await page.locator(".plot").all())
        await expect(plot.locator("> svg")).toBeAttached();
      await page.evaluate(() => {
        for (const box of document.querySelectorAll("details")) box.open = true;
      });
      if (view !== "ai/r1_1")
        await expect(page.locator("#tabs a[aria-current]")).toBeInViewport({
          ratio: 0.9,
        });
      // A phone shows the first rows of the ranking until all are asked for.
      const all = page.locator("button.all");
      if (await all.isVisible()) await all.click();
      const wrong = await faults(page);
      if (wrong.length > 0) found[view || "ranking"] = wrong;
    }
    expect(found).toEqual({});
  });

test("the AI tournament page leaves out what nobody has and tells a final from the live rating", async ({
  page,
}) => {
  const results = awkwardResults();
  const filmed = results.videos[1];
  if (!filmed) throw new Error("the results have no films");
  results.videos.push({ ...filmed, title: "An older one" });
  // With a still, nothing of a film loads until it is played.
  const still = "https://github.com/user-attachments/assets/still";
  Object.assign(filmed, { picture: still });
  await open(page, results);
  const view = page.locator("#view");
  await expect(view.locator(".ranking tbody tr")).toHaveCount(8);
  await expect(view).not.toContainText("Winners of final");
  await expect(view).not.toContainText("What the ranking counts");
  await expect(view).not.toContainText("Server load");
  await expect(view.locator("option", { hasText: "server" })).toHaveCount(0);
  await view.locator("button.all").click();
  expect(await view.locator(".ranking tbody tr").count()).toBeGreaterThan(8);
  await view.locator("button.all").click();
  await expect(view.locator(".ranking tbody tr")).toHaveCount(8);
  await page.locator("#tabs a", { hasText: "Finals" }).click();
  await expect(view).toContainText("Winners of final 1 (23 December)");
  await expect(view).toContainText("A final is being played now");
  await expect(
    view.locator("th", { hasText: "Chance to be the best" }).first(),
  ).toBeAttached();
  await expect(view).toContainText("Result by 25 Dec");
  await page.locator("#tabs a", { hasText: "Ranking" }).click();

  // One lucky game does not lead; a first measured load brings its column back.
  const [first, second] = results.ais;
  if (!first || !second) throw new Error("the results have no AIs");
  Object.assign(second, { rating: 1900, error: 200, games: 1 });
  Object.assign(first, { server_load: 1.2, server_load_per_unit: 1.1 });
  await page.reload();
  await expect(view.locator(".leader-card strong")).toContainText(first.name);
  await expect(view.locator(".ranking td.rating").first()).toHaveText("1,611");
  await expect(view).not.toContainText("Likely range");
  await expect(view.locator(".ranking tbody tr").first()).toContainText(
    first.name,
  );
  await expect(
    view.locator(".ranking th", { hasText: "Server load" }),
  ).toHaveCount(1);

  // A film stands in its game's own row and loads when it is opened.
  await page.locator("#tabs a", { hasText: "Games" }).click();
  // An older film of the same game has no row, so it stays among the cards.
  await expect(view.locator(".videos article")).toHaveCount(7);
  const film = view.locator(".games details.film").first();
  await expect(film.locator("video")).toHaveCount(0);
  await film.locator("summary").click();
  const player = film.locator("video");
  await expect(player).toHaveAttribute("poster", still);
  await expect(player).toHaveAttribute("preload", "none");
  // The ground is made from open data: its makers stand under every film.
  await expect(view.locator(".videos + .credit")).toContainText(CREDIT);
  await expect(film.locator(".credit a", { hasText: "BY-SA" })).toHaveAttribute(
    "href",
    "https://creativecommons.org/licenses/by-sa/4.0/",
  );
});

test("the AI tournament page explains the grading that holds and marks when it changed", async ({
  page,
}) => {
  const results = awkwardResults();
  await open(page, results);
  const view = page.locator("#view");
  for (const tab of ["Ranking", "Families"]) {
    await page.locator("#tabs a", { hasText: tab }).click();
    const chapters = view.locator(".chapters button");
    await expect(chapters).toHaveCount(5);
    const all = chapters.first();
    await expect(all).toContainText("All");
    await expect(all).toHaveAttribute("aria-pressed", "true");
    await expect(view.locator(".reset")).toHaveCount(3);
    if (tab === "Ranking") {
      const leaders = view.locator("path.line:not(.context)");
      await expect(leaders).toHaveCount(12);
      await expect(view.locator(".period-label")).toHaveCount(4);
      await expect(view).toContainText("Score = rating minus uncertainty");
    } else {
      const trace = view.locator("path.line").first();
      await expect(trace).toHaveAttribute("d", /^M[^M]*M[^M]*M[^M]*M[^M]*$/);
    }
    const mark = view.locator("svg", { hasText: "graded anew" });
    await expect(mark).toHaveCount(1);
    await chapters.nth(1).click();
    await expect(view.locator(".reset")).toHaveCount(0);
    await chapters.last().click();
    await expect(view.locator(".reset")).toHaveCount(1);
  }
  await page.locator("#tabs a", { hasText: "Workshop" }).click();
  await expect(view).toContainText("How an AI enters and leaves the league");
  await view.getByText("Scoring and game sizes").click();
  await expect(view).toContainText("falling never pays");
  await expect(view).toContainText("Practice games of the coding agents count");

  await expect(view).toContainText("do not compare with those after");
  await expect(view).toContainText("The yardstick, the game’s old AI, stays");
});

test("the AI tournament page shows strength against thinking time and the best of each level", async ({
  page,
}) => {
  const results = awkwardResults();
  await open(page, results);
  const part = page
    .locator("section")
    .filter({ hasText: "Strength against thinking time" });
  await expect(part.locator("line.spread:not(.context)")).toHaveCount(2);
  await expect(part.locator("li")).toHaveText([
    /^Light, up to 0\.6 ms.* 1Rating 1,641 ± 41, 93 µs a decision\. 199 realms of it think with 0\.2 of one processor thread\.$/,
    /^Heavy, up to 25 ms.* 9Rating 1,569 ± 57, 197 µs a decision\. 199 realms/,
  ]);

  // Without levels, also in a file from before they existed, the page tells
  // what is both strong and cheap.
  Reflect.deleteProperty(results, "best_of_level");
  await page.reload();
  await expect(page.locator("#view")).toContainText("Strong or cheap");
  await expect(page.locator("line.spread")).toHaveCount(0);
});

test("the AI tournament page tells the kinds of games apart", async ({
  page,
}) => {
  const results = awkwardResults();
  await open(page, results);
  const view = page.locator("#view");
  await page.locator("#tabs a", { hasText: "Workshop" }).click();
  await expect(view).toContainText(
    "They have 20 or 50 realms and stop after 60, 90 or 150 minutes",
  );

  await page.locator("#tabs a", { hasText: "Games" }).click();
  const games = view.locator("section", { hasText: "Latest games" });
  const rows = games.locator("tbody tr");
  await expect(rows.nth(2)).toContainText(
    "water to cross · started from a save at minute 90",
  );
  for (const plain of [1, 6]) {
    await expect(rows.nth(plain)).toContainText("Suffolk and Essex");
    await expect(rows.nth(plain)).not.toContainText("water");
    await expect(rows.nth(plain)).not.toContainText("save");
  }

  await page.locator("#tabs a", { hasText: "Workshop" }).click();
  const played = view.locator("section", { hasText: "Kinds of games" });
  const kinds = played.locator("tbody tr");
  // The games of four that nobody has played are left out.
  await expect(kinds).toHaveCount(6);
  await expect(kinds.nth(0)).toContainText("the test of a new AI");
  await expect(kinds.nth(1)).toContainText("13 min");
  await expect(kinds.nth(1)).toContainText("learned from games");
  await expect(kinds.nth(2)).toContainText("still a guess");
  await expect(kinds.nth(3)).toContainText("1 h 57 min, a guess");
  await expect(kinds.nth(3)).toContainText("it is the largest");
  await expect(kinds.nth(4)).toContainText("from a saved game");
  await expect(kinds.nth(5)).toContainText("four times the ground for each");

  await page.evaluate(() => {
    location.hash = "#/ai/r1_1";
  });
  const grounds = view.locator("section", {
    hasText: "On land and across water",
  });
  const tiles = grounds.locator(".tiles > div");
  await expect(tiles).toHaveCount(5);
  await expect(tiles.nth(0)).toHaveText("On land, 20 realms1.33×443 starts");
  await expect(tiles.nth(1)).toHaveText(
    "Across water, 50 realms0.66×only 4 starts",
  );
  await expect(tiles.nth(2)).toContainText("On land, from a save");
  await expect(tiles.nth(3)).toContainText("Across water, on a wide map");

  // Results of a league that recorded none of it.
  for (const one of results.ais) Reflect.deleteProperty(one, "kinds");
  Reflect.deleteProperty(results.status, "settings");
  await page.reload();
  await expect(view).toContainText("From good and bad starts");
  await expect(grounds).toHaveCount(0);
  await page.locator("#tabs a", { hasText: "Workshop" }).click();
  await expect(view).toContainText("At work now");
  await expect(view).not.toContainText("Kinds of games");
});

for (const width of [375, 1440])
  test(`the first page shows the strongest AI and the newest film with a still at ${width} px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    const results = awkwardResults();
    const [best, lucky] = results.ais;
    if (!best || !lucky) throw new Error("no AI");
    // The highest rating does not lead while it is this uncertain, here as on
    // the tournament's page.
    Object.assign(lucky, { state: "champion", rating: 1700, error: 80 });
    const still = "https://github.com/user-attachments/assets/still";
    Object.assign(results.videos[1] ?? {}, { picture: still });
    await serve(page, results);
    const asked: string[] = [];
    page.on("request", (request) => asked.push(request.url()));
    await page.goto(`${site}index.html`);
    await expect(page.locator("#champion")).toContainText(best.name);
    await expect(page.locator("#champion svg")).toBeVisible();
    const film = page.locator("#newest video");
    await expect(film).toHaveAttribute("src", results.videos[1]?.url ?? "");
    await expect(film).toHaveAttribute("poster", still);
    await expect(page.locator("#newest .credit")).toContainText(CREDIT);
    expect(await faults(page)).toEqual([]);
    // Nothing of a film is loaded before somebody plays it.
    expect(asked.filter((url) => url.includes("/assets/film"))).toEqual([]);
  });

test("the first page stands without the tournament's results", async ({
  page,
}) => {
  await serve(page, awkwardResults());
  await page.route("**/results.json", (route) => route.abort());
  await page.goto(`${site}index.html`);
  await expect(page.locator("#newest")).toHaveCount(0);
  await expect(page.locator("#champion")).toHaveCount(0);
  await expect(page.locator("h1")).toBeVisible();
});

test("every family has arms of its own, and they do not need colour to differ", async ({
  page,
}) => {
  await open(page, awkwardResults());
  const seen = await page.evaluate(async () => {
    const { arms, setFamilies, shield } = await import(
      new URL("ai/shields.js", location.href).href
    );
    const names = Array.from({ length: 120 }, (_, n) => `Family ${n}`);
    setFamilies(names.map((name) => ({ name })));
    const before = names.map((name) => shield(name).outerHTML.length > 0);
    return {
      drawn: before.every(Boolean) && !shield(names[119]).querySelector("text"),
      titles: names.every(
        (name) => shield(name).querySelector("title").textContent === name,
      ),
      arms: names.map((_, n) => arms(n)),
      // In the dark band of the first page the arms are the same.
      fills: [".masthead", "main"].map((place) =>
        names.slice(0, 2).map((name) => {
          const drawing = shield(name);
          document.querySelector(place)?.append(drawing);
          return getComputedStyle(drawing.querySelector(".charge")).fill;
        }),
      ),
      unknown: shield("Nobody").querySelector("text")?.textContent,
    };
  });
  expect(seen.drawn && seen.titles).toBe(true);
  expect(seen.unknown).toBe("N");
  expect(seen.fills[0]).toEqual(seen.fills[1]);
  expect(new Set(seen.fills[0]).size).toBe(2);
  type Arms = { colour: number; tone: number; charge: number };
  const list: Arms[] = seen.arms;
  const whole = (one: Arms) => `${one.colour} ${one.tone} ${one.charge}`;
  expect(new Set(list.map(whole)).size).toBe(list.length);
  // Without the colour: no two alike among any 36 in a row.
  const shape = (one: Arms) => `${one.tone} ${one.charge}`;
  for (let from = 0; from + 36 <= list.length; from += 1)
    expect(new Set(list.slice(from, from + 36).map(shape)).size).toBe(36);
  list.slice(1).forEach((one, n) => {
    expect(one.colour).not.toBe(list[n]?.colour);
    expect(one.charge).not.toBe(list[n]?.charge);
  });
});

for (const width of [375, 1440])
  test(`the lines of the leading families end in their arms at ${width} px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    const results = awkwardResults();
    // The ninth and tenth lead, in the colours of the first and second.
    results.families.slice(8, 10).forEach((one) => (one.best = 1700));
    await open(page, results);
    await page.evaluate(() => {
      location.hash = "#/families";
    });
    const chart = page.locator("#view .plot").first();
    await expect(chart.locator("svg .shield")).toHaveCount(8);
    await expect(chart.locator("path.line:not(.context)")).toHaveCount(8);
    await expect(page.locator("#view .legend li")).toHaveCount(8);
    await expect(chart.locator("text.end")).toHaveCount(width < 520 ? 0 : 8);
    // Two families of one colour have another stroke.
    const strokes = await chart
      .locator("path.line:not(.context)")
      .evaluateAll((all) =>
        all.map(
          (one) =>
            `${one.getAttribute("stroke")} ${one.getAttribute("stroke-dasharray")}`,
        ),
      );
    expect(new Set(strokes).size).toBe(8);
    // Arms and names stand inside the drawing and not on each other.
    const boxes = await chart.locator("svg .shield").evaluateAll((all) =>
      all
        .map((one) => one.getBoundingClientRect())
        .sort((a, b) => a.top - b.top)
        .map(({ top, bottom, right }) => ({ top, bottom, right })),
    );
    boxes.forEach((box, n) => {
      expect(box.right).toBeLessThanOrEqual(width);
      expect(box.top).toBeGreaterThanOrEqual((boxes[n - 1]?.bottom ?? 0) - 0.5);
    });
  });
