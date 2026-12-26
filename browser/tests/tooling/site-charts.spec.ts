import { readFile } from "node:fs/promises";
import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";

// The chart script of the site (docs/site.md) on made-up games, without a
// server: two places, one ten times as costly, and a cost that halves.
const look = new URL("../../../crates/harness/src/site/look/", import.meta.url);
const site = "http://localhost:4173/";

const hour = (n: number) =>
  new Date(Date.UTC(2026, 11, 1, n)).toISOString().slice(0, 19) + "Z";
// Each run ends with its visit: the line breaks between two.
const runs: (string | number | null)[][] = Array.from(
  { length: 40 },
  (_, n) => {
    const place = Math.floor(n / 10) % 2;
    const visit = Math.floor(n / 10);
    return [hour(n * 12), place, `sha${n}`, place ? 2000 : 1000, "", visit];
  },
);
const cost = runs.map(
  ([, place], n) => (place ? 1000 : 100) * (n < 35 ? 1 : 0.5),
);
const block = {
  places: ["Aland", "Bland"],
  runs: { late: runs },
  pulls: { sha39: [7, "A <b>title</b>"] },
  graphs: {
    work: {
      r: "late",
      l: [{ n: "Work", v: cost }],
      b: "lower",
      u: "steps",
      s: false,
      d: true,
      f: [
        [10, 0],
        [1, 0],
      ],
      g: [
        [5, 0],
        [1, 0],
      ],
    },
  },
};
const body = (data: unknown) => `<main><form class="settings">
  <label><input type="radio" name="period" value="7">Week</label>
  <label><input type="radio" name="period" value="0" checked>All</label>
  <label><input type="checkbox" name="scale">Same scale</label>
  <label><input type="checkbox" name="unit">Per 1,000 units</label></form>
  <figure class="graph" id="work" tabindex="0"><figcaption><h3>Work</h3>
  <div class="now"><b></b><small class="moved"></small></div></figcaption>
  <div class="plot"></div><small class="remark"></small></figure></main>
  <script type="application/json" id="points">${JSON.stringify(data).replaceAll("<", "\\u003c")}</script>`;

async function open(page: Page, data: unknown = block) {
  await page.route("**/*", async (route) => {
    const name = route.request().url().slice(site.length);
    if (name === "page.html")
      return route.fulfill({
        contentType: "text/html",
        body: `<!doctype html><meta charset="utf-8"><link rel="stylesheet" href="site.css"><script defer src="site.js"></script>${body(data)}`,
      });
    if (name !== "site.css" && name !== "site.js") return route.abort();
    return route.fulfill({
      contentType: name.endsWith("css") ? "text/css" : "text/javascript",
      body: await readFile(new URL(name, look), "utf8"),
    });
  });
  await page.goto(`${site}page.html`);
  await expect(page.locator("path.line").first()).toBeAttached();
}

const halved = "−50% on Bland since 16 Dec, better";

test("one scale joins the places, shows the halving, and is remembered", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 700 });
  await open(page);
  // As measured, the line breaks at each of the three moves.
  await expect(page.locator("path.line")).toHaveCount(4);
  await expect(page.locator(".now b")).toHaveText("500");
  await expect(page.locator(".moved")).toHaveText(halved);
  await page.getByLabel("Same scale").check();
  await expect(page.locator("path.line")).toHaveCount(1);
  // The change stays that of the latest place.
  await expect(page.locator(".moved")).toHaveText(halved);
  await page.reload();
  await expect(page.getByLabel("Same scale")).toBeChecked();
  await expect(page.locator("path.line")).toHaveCount(1);
  await page.getByLabel("Per 1,000 units").check();
  await expect(page.locator(".now b")).toHaveText("250");
  await page.getByLabel("Week").check();
  await expect(page.locator(".moved")).toHaveText(halved);
  const wide = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(wide).toBeLessThanOrEqual(375);
});

test("a break names the new place and size, and few games give no percent", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 700 });
  const moved = structuredClone(block);
  // Two more games on Bland, with a quarter of the units.
  for (const n of [40, 41])
    moved.runs.late.push([hour(n * 12), 1, `sha${n}`, 500, "", 4]);
  moved.graphs.work.l = [{ n: "Work", v: [...cost, 5000, 5000] }];
  await open(page, moved);
  await expect(page.locator("path.line")).toHaveCount(5);
  await expect(page.locator(".place").first()).toHaveText("Bland, 500 units");
  await expect(page.locator(".moved")).toHaveText(
    "Bland since 21 Dec: too new to compare",
  );
  // The words beside it leave the chart's name its room.
  const name = await page.locator("#work h3").boundingBox();
  expect(name?.width).toBeGreaterThan(120);
});

test("a handful gives no percent", async ({ page }) => {
  const few = structuredClone(block);
  few.graphs.work.l = [{ n: "Work", v: cost.map((_, n) => (n < 35 ? 1 : 2)) }];
  await open(page, few);
  await expect(page.locator(".now b")).toHaveText("2");
  await expect(page.locator(".moved")).toHaveText("");
});

test("the keys and a touch show value, date, place and pull request", async ({
  page,
}) => {
  await open(page);
  await page.locator("#work").focus();
  await page.keyboard.press("ArrowLeft");
  const tip = page.locator(".tip");
  await expect(tip).toContainText("500 steps");
  await expect(tip).toContainText("20 Dec, 12:00, Bland");
  // A title is text, never markup.
  await expect(tip.getByRole("link")).toHaveText("#7 A <b>title</b>");
  await expect(tip.getByRole("link")).toHaveAttribute("href", /\/pull\/7$/);
  await page.keyboard.press("Escape");
  await expect(tip).toBeHidden();
  const box = await page.locator(".plot").boundingBox();
  if (!box) throw new Error("no chart");
  await page.mouse.click(box.x + 60, box.y + 60);
  await expect(tip).toContainText("Aland");
});

test("the words stay after a press until their link is followed", async ({
  page,
}) => {
  await open(page);
  const box = await page.locator(".plot").boundingBox();
  if (!box) throw new Error("no chart");
  await page.mouse.click(box.x + box.width - 9, box.y + 60);
  const link = page.locator(".tip").getByRole("link");
  await expect(link).toHaveText(/^#7/);
  const asked = page.waitForRequest(/\/pull\/7$/);
  await link.click();
  await asked;
});

test("a run without a place is drawn, and close lines have labels of their own", async ({
  page,
}) => {
  const odd = structuredClone(block);
  odd.runs.late = runs.map((run, n) =>
    n === 0 ? [run[0] ?? null, null, ...run.slice(2)] : run,
  );
  odd.graphs.work.l = [
    { n: "Work", v: cost.map((_, n) => 148334 + (n % 5) * 25) },
  ];
  await open(page, odd);
  const axis = await page.locator('.axis[text-anchor="end"]').allTextContents();
  const values = axis.filter((label) => /^[\d,.k]+$/.test(label));
  expect(values.length).toBeGreaterThan(2);
  expect(new Set(values).size).toBe(values.length);
});
