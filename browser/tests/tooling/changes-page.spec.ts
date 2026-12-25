import { readFile } from "node:fs/promises";
import { expect, type Page } from "@playwright/test";
import { test } from "../../server.js";

// The page of merged pull requests (docs/site.md) at 375 px, without a server:
// its script and style from the sources, its entries shaped as the site build
// writes them (crates/harness/src/site/changes/mod.rs, whose tests pin that HTML).
const files = new URL(
  "../../../crates/harness/src/site/changes/page/",
  import.meta.url,
);
const site = "http://localhost:4173/";
const store = "https://github.com/user-attachments/assets/";
const total = 130;

const entry = (n: number) => `<article class="entry" id="pr-${n}"
  data-area="${n % 2 ? "game" : "tools"}"${n % 10 ? "" : " data-film"}>
  <h3>Change ${n}${n === 3 ? " of the trebuchet" : ""}</h3>
  ${n % 10 ? "" : `<div class="film"><video controls preload="none" src="${store}${n}"></video></div>`}
  <p><b>Why</b> ${"averyveryverylongword".repeat(4)}</p>
  <small><a href="https://github.com/">#${n}</a>
  <time datetime="2026-12-${String(1 + Math.floor(n / 6)).padStart(2, "0")}T12:00:00Z">12:00</time>
  ${n % 2 ? "Game" : "Tools and tests"}</small></article>`;
const entries = (from: number, to: number) =>
  Array.from({ length: from - to + 1 }, (_, i) => entry(from - i)).join("");

/** Opens the page; returns every address it asked for beyond itself. */
async function open(page: Page) {
  const asked: string[] = [];
  const rust = await readFile(new URL("../mod.rs", files), "utf8");
  // The controls are those of the build, taken from its template.
  const form = rust.slice(
    rust.indexOf('<form class="controls"'),
    rust.indexOf("</form>") + 7,
  );
  await page.route("**/*", async (route) => {
    const name = route.request().url().replace(site, "");
    if (name !== "changes.html") asked.push(name);
    const asset = /^changes\/(app\.js|style\.css)$/.exec(name)?.[1];
    if (asset)
      return route.fulfill({
        contentType: asset.endsWith("js") ? "text/javascript" : "text/css",
        body: await readFile(new URL(asset, files), "utf8"),
      });
    const body =
      name === "changes.html"
        ? `<!doctype html><meta name="viewport" content="width=device-width">
          <link rel="stylesheet" href="changes/style.css"><main style="padding:16px">${form}
          <p id="state">${String(total)} changes</p>
          <div id="entries" data-parts="2">${entries(total, total - 11)}</div>
          <button id="more" type="button">Show more</button>
          <script type="module" src="changes/app.js"></script></main>`
        : name === "changes/1.html"
          ? // One was merged after the page was opened.
            entry(total + 6) + entries(total, 101)
          : name === "changes/0.html"
            ? entries(100, 1)
            : null;
    return body === null
      ? route.abort()
      : route.fulfill({ contentType: "text/html", body });
  });
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto(`${site}changes.html`);
  await expect(page.locator(".day").first()).toContainText("December 2026");
  return asked;
}

test("merged pull requests load in portions and are searched to the oldest", async ({
  page,
}) => {
  const asked = await open(page);
  const shown = page.locator("article");
  await expect(shown).toHaveCount(12);
  expect(asked.sort()).toEqual(["changes/app.js", "changes/style.css"]);
  await page.getByRole("button", { name: "Show more" }).click();
  await expect(shown).toHaveCount(24);
  expect(asked).not.toContain("changes/0.html");

  await page.getByRole("searchbox").fill("TREBUCHET change");
  await expect(page.locator("#state")).toHaveText("1 found");
  await expect(shown).toHaveId("pr-3");
  // The labels of an entry are not its words.
  await page.getByRole("searchbox").fill("why tools");
  await expect(page.locator("#state")).toHaveText("Nothing found");
  await page.getByRole("searchbox").fill("trebuchet");
  await page.getByRole("combobox").selectOption("tools");
  await expect(page.locator("#state")).toHaveText("Nothing found");
  await page.getByRole("searchbox").fill("");
  await page.getByRole("combobox").selectOption("");
  await page.getByRole("checkbox").check();
  await expect(shown.first()).toHaveId("pr-130");
  await page.getByRole("button", { name: "Show more" }).click();
  await expect(shown).toHaveCount(13);
  await expect(page.locator("#state")).toHaveText("13 found");
  const wide = await page.evaluate(
    () => document.documentElement.scrollWidth > innerWidth,
  );
  expect(wide, "nothing leaves the screen").toBe(false);
});

test("a film of a merged pull request loads only when it is played", async ({
  page,
}) => {
  const asked = await open(page);
  expect(asked.some((name) => name.startsWith(store))).toBe(false);
  await page
    .locator("video")
    .first()
    .evaluate((film: HTMLVideoElement) => void film.play().catch(() => null));
  await expect.poll(() => asked).toContain(`${store}130`);
  // One of the oldest entries, which came in a portion.
  await page.getByRole("checkbox").check();
  await page.getByRole("button", { name: "Show more" }).click();
  await expect(page.locator("article")).toHaveCount(13);
  await page
    .locator("#pr-10 video")
    .evaluate((film: HTMLVideoElement) => void film.play().catch(() => null));
  await expect.poll(() => asked).toContain(`${store}10`);
});

test("a film that GitHub did not send is asked for again, and can then be played by hand", async ({
  page,
}) => {
  const asked = await open(page);
  const film = page.locator("video").first();
  const tries = () => asked.filter((name) => name === `${store}130`).length;
  const play = () =>
    film.evaluate((it: HTMLVideoElement) => void it.play().catch(() => null));
  await play();
  await expect.poll(tries).toBe(3);
  await expect(film).not.toHaveAttribute("data-tried");
  await page.waitForTimeout(500);
  expect(tries(), "nothing loads by itself after that").toBe(3);
  await play();
  await expect.poll(tries).toBe(6);
});
