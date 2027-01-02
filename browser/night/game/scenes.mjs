/* global atob, Blob, console, createImageBitmap, localStorage, OffscreenCanvas, setTimeout */
// Pictures of the contest's scenes in the real client, without its panels (docs/scale/captains.md):
//   node night/game/scenes.mjs <folder with moments/ of aoe-contest --pictures> <maps> <out> [minutes]
// The log is public: it says counts and times, never a path or what the page said.
import { chromium } from "@playwright/test";
import { Buffer } from "node:buffer";
import fs from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { gameAssets } from "../../tests/game-assets.ts";
import { capture, HIDE, ready } from "./looks.js";
import { NAMES, MOST_BYTES, SIZE, VIEW, view } from "./scenes.js";
import { basePack, HOST, serve, token } from "./server.mjs";

const [scenes, packages, out, limit = "60"] = process.argv.slice(2);
const began = Date.now();
const seconds = () => Math.round((Date.now() - began) / 1000);
const say = (text) => console.log(`${seconds()} s: ${text}`);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const json = async (file) => JSON.parse(await fs.readFile(file, "utf8"));

/// The picture `text` (base64) as wide as the page shows it and small enough. Runs in the page.
const SMALL = async ([text, [w, h], most]) => {
  const bytes = Uint8Array.from(atob(text), (one) => one.charCodeAt(0));
  const image = await createImageBitmap(new Blob([bytes]));
  const canvas = new OffscreenCanvas(w, h);
  canvas.getContext("2d").drawImage(image, 0, 0, w, h);
  let small;
  for (let quality = 0.85; quality > 0.3; quality -= 0.1) {
    small = await canvas.convertToBlob({ type: "image/jpeg", quality });
    if (small.size <= most) break;
  }
  return [...new Uint8Array(await small.arrayBuffer())];
};

async function shoot(browser, folder, name, pack) {
  const about = await json(path.join(scenes, "moments", folder, "about.json"));
  const stop = await serve(folder, pack, scenes, packages);
  let page;
  try {
    page = await browser.newPage({ viewport: VIEW });
    page.setDefaultTimeout(180_000);
    const login = await page.request.post(HOST + "/admin/session", {
      data: { secret: token },
    });
    if (!login.ok()) throw new Error("no login");
    if (!pack) await gameAssets(page, true);
    await page.addInitScript(() =>
      localStorage.setItem(
        "aoeworld.map-layers",
        JSON.stringify({ active: "Custom", custom: { ownership: false } }),
      ),
    );
    const { x, y, zoom } = view(name, about);
    await page.goto(
      `${HOST}/?play=1&spectate=1#x=${x}&y=${y}&zoom=${zoom}&renderer=webgl2`,
    );
    await page.addStyleTag({ content: HIDE });
    const wait = () =>
      page.waitForFunction(ready, { whole: false, loading: true });
    await wait();
    await sleep(2_500);
    await wait();
    const large = await capture(page, false);
    if (!large) throw new Error("the page stopped");
    const small = [
      large.toString("base64"),
      [SIZE.width, SIZE.height],
      MOST_BYTES,
    ];
    return Buffer.from(await page.evaluate(SMALL, small));
  } finally {
    await page?.close();
    await stop();
  }
}

const prints = await json(path.join(scenes, "moments", "scenes.json"));
const pack = await basePack();
await fs.mkdir(out, { recursive: true });
// The pictures of the scenes that are as they were stay.
const made = await json(path.join(out, "pictures.json")).catch(() => ({}));
let done = 0;
const browser = await chromium.launch({
  args: [
    "--no-sandbox",
    "--use-angle=swiftshader",
    "--enable-unsafe-swiftshader",
    "--ignore-gpu-blocklist",
  ],
});
try {
  for (const [kind, print] of Object.entries(prints)) {
    if (seconds() > 60 * Number(limit)) {
      say("the time is up: the next run makes the others");
      break;
    }
    try {
      const pictures = [];
      for (const name of NAMES)
        pictures.push(await shoot(browser, `${kind}-${name}`, name, pack));
      // All three or none: one picture alone does not show what the scene asks.
      for (const [i, bytes] of pictures.entries())
        await fs.writeFile(path.join(out, `${kind}-${NAMES[i]}.jpg`), bytes);
      made[kind] = print;
      done += 1;
      await fs.writeFile(path.join(out, "pictures.json"), JSON.stringify(made));
      say(`${kind} has its pictures`);
    } catch (error) {
      // The message could name a file of the art.
      say(
        `${kind} is left out: ${error.name === "TimeoutError" ? "timed out" : "it failed"}`,
      );
    }
  }
} finally {
  await browser.close();
}
say(`${done} of ${Object.keys(prints).length} scenes`);
