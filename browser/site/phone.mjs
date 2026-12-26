// Pictures of the published site at the width of a phone, and what is hard to read there
// (docs/site.md). Opens public pages only. Writes PNGs and report.md into reports/site-pictures;
// fails when a page does not open or its script fails, never for a finding.
/* global process, console, document, getComputedStyle, scrollTo, setTimeout, URL */
import { chromium } from "@playwright/test";
import { mkdirSync, writeFileSync } from "node:fs";

const base = "https://anko59.github.io/AoeWorld/";
const out = "../reports/site-pictures";
const WIDTH = 390;
const SLICE = 1700;
const SLICES = 6;
/** The tournament draws its page from results; without any it says so. */
const VIEW = "#view section, #view .empty";
const PAGES = [
  ...[
    "index",
    "changes",
    "unseen",
    "stage-early",
    "stage-middle",
    "stage-late",
    "cost",
    "browser",
    "ci",
    "delivery",
    "contributors",
  ].map((name) => ({ name, path: `${name}.html` })),
  { name: "ai", path: "ai.html", ready: VIEW },
  {
    name: "ai-workshop",
    path: "ai.html#/workshop",
    ready: VIEW,
    shows: "Kinds of games",
  },
  { name: "ai-families", path: "ai.html#/families", ready: VIEW },
  { name: "ai-agents", path: "ai.html#/agents", ready: VIEW },
  { name: "ai-games", path: "ai.html#/games", ready: VIEW },
  {
    name: "ai-one",
    path: "ai.html",
    ready: VIEW,
    open: ".leader-card a",
    shows: "On land and across water",
  },
];

/** Runs in the page: what a reader with a phone `wide` pixels wide struggles with, by kind. */
function inspect(wide) {
  const found = {};
  const add = (kind, text) => {
    (found[kind] ??= new Set()).add(text);
  };
  const named = (element) => {
    const classes = element.getAttribute("class")?.trim().split(/\s+/) ?? [];
    return [element.tagName.toLowerCase(), ...classes].join(".");
  };
  const says = (element) => {
    const text = element.textContent.trim().replace(/\s+/g, " ");
    return `${named(element)} "${text.slice(0, 40)}"`;
  };
  const numbers = (colour) => (colour.match(/[\d.]+/g) ?? []).map(Number);
  const light = (colour) => {
    const [r, g, b] = colour.slice(0, 3).map((part) => {
      const share = part / 255;
      return share <= 0.03928
        ? share / 12.92
        : ((share + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const behind = (element) => {
    for (let at = element; at; at = at.parentElement) {
      const style = getComputedStyle(at);
      // The colour behind text on a picture or a gradient is not known.
      if (style.backgroundImage !== "none") return undefined;
      const colour = numbers(style.backgroundColor);
      if (colour.length === 3 || colour[3] > 0.9) return colour;
    }
    return [255, 255, 255];
  };
  const scrolls = (element) => {
    for (let at = element.parentElement; at; at = at.parentElement)
      if (/auto|scroll|hidden/.test(getComputedStyle(at).overflowX))
        return at !== document.body && at !== document.documentElement;
    return false;
  };
  // Text for screen readers alone is kept in a box of one pixel.
  const unseen = (element) => {
    if (
      !element.checkVisibility({
        opacityProperty: true,
        visibilityProperty: true,
      })
    )
      return true;
    for (let at = element; at; at = at.parentElement) {
      const { width, height } = at.getBoundingClientRect();
      if (
        width <= 1 &&
        height <= 1 &&
        getComputedStyle(at).overflowX !== "visible"
      )
        return true;
    }
    return false;
  };
  for (const element of document.body.querySelectorAll("*")) {
    const box = element.getBoundingClientRect();
    const style = getComputedStyle(element);
    if (!box.width || !box.height || unseen(element)) continue;
    const text = [...element.childNodes].some(
      (node) => node.nodeType === 3 && node.textContent.trim(),
    );
    if (text) {
      const size = parseFloat(style.fontSize);
      if (size < 12) add("small text", `${size}px ${says(element)}`);
      const back = behind(element);
      if (back && !element.closest("svg")) {
        const [high, low] = [light(numbers(style.color)), light(back)].sort(
          (a, b) => b - a,
        );
        const contrast = (high + 0.05) / (low + 0.05);
        if (contrast < 4.5)
          add("weak contrast", `${contrast.toFixed(1)} ${says(element)}`);
      }
    }
    if (
      /^(A|BUTTON|SELECT|SUMMARY|INPUT)$/.test(element.tagName) &&
      box.height < 28 &&
      !element.closest("p, li, td")
    )
      add("small button", `${Math.round(box.height)}px ${says(element)}`);
    const wider = element.scrollWidth > element.clientWidth + 2;
    if (wider && /auto|scroll/.test(style.overflowX))
      add("scrolls sideways", named(element));
    if (wider && style.overflowX === "hidden" && box.width > 1)
      add("cut off", says(element));
    // Not innerWidth: a phone's grows with what is too wide.
    if (box.right > wide + 2 && !scrolls(element))
      add("past the edge", says(element));
  }
  return {
    width: document.documentElement.scrollWidth,
    height: document.documentElement.scrollHeight,
    found: Object.entries(found).map(([kind, all]) => [kind, [...all]]),
  };
}

async function picture(browser, { name, path, ready, open, shows }) {
  const page = await browser.newPage({
    viewport: { width: WIDTH, height: 844 },
    deviceScaleFactor: 1.5,
    isMobile: true,
    hasTouch: true,
  });
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  try {
    const answer = await page.goto(new URL(path, base).href, {
      waitUntil: "load",
      timeout: 30_000,
    });
    if (!answer?.ok()) throw new Error(`answered ${answer?.status()}`);
    if (ready) await page.locator(ready).first().waitFor({ timeout: 15_000 });
    const link = open && page.locator(open).first();
    if (link && (await link.count())) await link.click();
    // The runner's default font has no bold type, which every phone's has.
    await page.addStyleTag({
      content: 'body { font-family: "Liberation Sans", sans-serif; }',
    });
    // Charts are drawn when they come into view.
    await page.evaluate(async () => {
      for (let y = 0; y < document.body.scrollHeight; y += 600) {
        scrollTo(0, y);
        await new Promise((next) => setTimeout(next, 60));
      }
      scrollTo(0, 0);
    });
    // Pictures and fonts of the page, not a state to wait for.
    await page.waitForTimeout(1_500);
    const seen = await page.evaluate(inspect, WIDTH);
    if (shows && !(await page.getByText(shows).first().isVisible()))
      seen.found.push(["not shown", [shows]]);
    for (let at = 0; at < SLICES && at * SLICE < seen.height; at += 1)
      await page.screenshot({
        path: `${out}/${name}-${at + 1}.png`,
        fullPage: true,
        clip: {
          x: 0,
          y: at * SLICE,
          width: WIDTH,
          height: Math.min(SLICE, seen.height - at * SLICE),
        },
      });
    return { name, errors, ...seen };
  } catch (error) {
    return { name, errors: [...errors, String(error)], found: [] };
  } finally {
    await page.close();
  }
}

mkdirSync(out, { recursive: true });
const browser = await chromium.launch();
const pages = [];
for (const page of PAGES) pages.push(await picture(browser, page));
await browser.close();

const report = pages.flatMap(({ name, width, height, errors, found }) => [
  `## ${name}`,
  ...(width
    ? [`${width} px wide on a ${WIDTH} px phone, ${height} px tall`]
    : []),
  ...errors.map((error) => `- ERROR ${error}`),
  ...found.flatMap(([kind, all]) => [
    `- ${kind}: ${all.length}`,
    ...all.slice(0, 15).map((text) => `  - ${text}`),
  ]),
  "",
]);
writeFileSync(`${out}/report.md`, report.join("\n"));
console.log(report.join("\n"));
if (pages.some((page) => page.errors.length > 0)) process.exitCode = 1;
