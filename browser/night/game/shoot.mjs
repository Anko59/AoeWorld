/* global console, document, fetch, performance, setInterval, clearInterval, setTimeout, window */
// Films the kept moments of the night in the real client, with its interface (docs/scale/nightly-film.md):
//   node night/game/shoot.mjs <folder of the stages> <folder of the map packages> <out>
// The way of the tournament's films: the whole map, pictures each twice as near, then the ground.
// Every moment has a server of its own. The log is public: it says counts and times, never a name or a path.
import { chromium } from "@playwright/test";
import { Buffer } from "node:buffer";
import { spawn } from "node:child_process";
import fs from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { read } from "../story.js";
import { plan } from "./plan.js";

const [stages, packages, out] = process.argv.slice(2);
const root = path.join(
  path.dirname(fileURLToPath(import.meta.url)),
  "../../..",
);
const PORT = 8_391;
const HOST = `http://127.0.0.1:${PORT}`;
const [W, H] = [1600, 900];
/// The zoom on the ground, and the part of the real speed the game runs at there: a runner draws in
/// software, so it films in slow motion and the cut plays it at the game's own speed.
const GROUND = 0.75;
const SLOW = 0.25;
/// Seconds of the game filmed of one moment.
const SECONDS = 8;
const LEAST = 3;
const HIDE =
  "#playground > :not(canvas), body > :not(#playground) { visibility: hidden !important }";
const NO_CLOCK = "#game-clock { visibility: hidden !important }";
const began = Date.now();
const say = (text) =>
  console.log(`${Math.round((Date.now() - began) / 1000)} s: ${text}`);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const json = async (file) => JSON.parse(await fs.readFile(file, "utf8"));

async function post(at, body) {
  const answer = await fetch(HOST + at, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!answer.ok) throw new Error(`the server answered ${answer.status}`);
}

/// The base pack of the art: the only one that links to the buildings and the civilisations. None
/// at all is a trial with the client's own made-up art.
async function basePack() {
  const packs = path.join(root, "local-assets/packs");
  const has = (pack, part) =>
    fs.access(path.join(packs, pack, part)).then(
      () => true,
      () => false,
    );
  const all = await fs.readdir(packs).catch(() => []);
  if (!all.length) return null;
  for (const pack of all)
    if ((await has(pack, "buildings")) && (await has(pack, "civilisations")))
      return path.join("local-assets/packs", pack);
  throw new Error("the art is not that of the current game: publish it again");
}

async function serve(folder, pack) {
  const server = spawn(path.join(root, "target/release/aoe-server"), [], {
    cwd: root,
    stdio: "ignore",
    env: {
      ...process.env,
      AOE_BIND: `127.0.0.1:${PORT}`,
      AOE_SCENARIO: "smoke",
      AOE_WATCH_GAME: path.resolve(stages, "moments", folder),
      AOE_MAP_PACKAGE_DIRECTORY: path.resolve(packages),
      ...(pack ? { AOE_ASSET_PACK: pack } : {}),
    },
  });
  const ended = new Promise((done) => server.once("exit", () => done("ended")));
  const stop = async () => {
    server.kill("SIGTERM");
    if ((await Promise.race([ended, sleep(15_000)])) !== "ended") {
      server.kill("SIGKILL");
      await ended;
    }
  };
  for (const end = Date.now() + 420_000; Date.now() < end; await sleep(200)) {
    if (server.exitCode !== null) throw new Error("the server ended");
    const well = await fetch(`${HOST}/health`).catch(() => null);
    if (well?.ok) return stop;
  }
  await stop();
  throw new Error("the server did not start");
}

/// A page that looks at one place. Its clock can run slowly, as the game does while it is filmed.
async function open(browser, { x, y }, zoom) {
  const page = await browser.newPage({ viewport: { width: W, height: H } });
  page.setDefaultTimeout(300_000);
  await page.addInitScript(() => {
    const now = performance.now.bind(performance);
    const next = window.requestAnimationFrame.bind(window);
    let [rate, since, shown] = [1, 0, 0];
    const slowed = (at) => shown + (at - since) * rate;
    window.filmAt = (to) => {
      const at = now();
      [shown, since, rate] = [slowed(at), at, to];
    };
    performance.now = () => slowed(now());
    window.requestAnimationFrame = (draw) => next((at) => draw(slowed(at)));
  });
  await page.goto(
    `${HOST}/?play=1&spectate=1#x=${x}&y=${y}&zoom=${zoom}&renderer=webgl2`,
  );
  await page.waitForFunction(() => {
    const seen = document.querySelector("#scene")?.dataset;
    return (
      seen?.connected === "true" &&
      seen.viewPainted === "true" &&
      !Number(seen.chunksPending)
    );
  });
  await sleep(2_500); // the last figures are decoded after the ground
  return page;
}

const picture = (page, folder, name) =>
  page.screenshot({
    path: path.join(folder, `${name}.jpg`),
    type: "jpeg",
    quality: 90,
  });

async function look(browser, scene, at, folder) {
  const page = await open(browser, at, at.zoom);
  if (!scene.clock) await page.addStyleTag({ content: NO_CLOCK });
  if (at.interface) await picture(page, folder, at.interface);
  const hidden = await page.addStyleTag({ content: HIDE });
  await sleep(400);
  await picture(page, folder, at.name);
  await hidden.evaluate((style) => style.remove());
  return page;
}

/// Every new picture of the ground while the game runs, with its time.
async function film(page, folder) {
  const cdp = await page.context().newCDPSession(page);
  const list = [];
  const writes = [];
  cdp.on("Page.screencastFrame", (frame) => {
    const file = `g${String(list.length).padStart(4, "0")}.jpg`;
    list.push({ file, at: frame.metadata.timestamp });
    writes.push(
      fs.writeFile(path.join(folder, file), Buffer.from(frame.data, "base64")),
    );
    cdp
      .send("Page.screencastFrameAck", { sessionId: frame.sessionId })
      .catch(() => {});
  });
  await post("/match/speed", { percent: SLOW * 100 });
  await page.evaluate((slow) => window.filmAt(slow), SLOW);
  await cdp.send("Page.startScreencast", { format: "jpeg", quality: 90 });
  await post("/match/pause", { paused: false });
  await sleep((SECONDS * 1000) / SLOW);
  await cdp.send("Page.stopScreencast");
  await post("/match/pause", { paused: true });
  await Promise.all(writes);
  const from = list[0]?.at ?? 0;
  return list.map((one) => ({ file: one.file, at: (one.at - from) * SLOW }));
}

async function shoot(browser, scene, folder, pack) {
  const stop = await serve(scene.folder, pack);
  const pages = [];
  try {
    await post("/match/pause", { paused: true });
    const middle = scene.tiles / 2;
    const whole = Math.min(
      W / scene.tiles / 128,
      (H * 0.94) / scene.tiles / 64,
    );
    const views = [
      { x: middle, y: middle, zoom: whole, name: "whole", interface: "map" },
    ];
    for (let zoom = GROUND; zoom > whole * 1.5; zoom /= 2)
      views.splice(1, 0, { x: scene.x, y: scene.y, zoom, name: `z${zoom}` });
    for (const view of views) {
      // A page that stopped while it loaded is opened once more.
      const page = await look(browser, scene, view, folder).catch(() =>
        look(browser, scene, view, folder),
      );
      pages.push(page);
      if (view.zoom !== GROUND) await pages.pop().close();
    }
    const ground = await film(pages[0], folder);
    if (ground.length < 8) throw new Error("the ground was hardly drawn");
    return { views, ground };
  } finally {
    for (const page of pages) await page.close();
    await stop();
  }
}

const folders = await fs.readdir(path.join(stages, "moments"));
const moments = await Promise.all(
  folders.map(async (folder) => ({
    folder,
    ...(await json(path.join(stages, "moments", folder, "about.json"))),
  })),
);
moments.sort((a, b) => a.tick - b.tick);
const film_ = plan(
  read(await fs.readFile(path.join(stages, "notes.jsonl"), "utf8")),
  moments,
);
const pack = await basePack();
await fs.rm(out, { recursive: true, force: true });
await fs.mkdir(out, { recursive: true });
const browser = await chromium.launch({
  args: [
    "--no-sandbox",
    "--use-angle=swiftshader",
    "--enable-unsafe-swiftshader",
    "--ignore-gpu-blocklist",
  ],
});
const shown = [];
say(
  `${moments.length} moments kept, ${film_.scenes.length} to film, ${pack ? "the game's own" : "made-up"} art`,
);
const beat = setInterval(() => say("filming"), 300_000);
try {
  for (const [at, scene] of film_.scenes.entries()) {
    const folder = path.join(out, String(at));
    await fs.mkdir(folder);
    try {
      const made = await shoot(browser, scene, folder, pack);
      shown.push({ ...scene, ...made, at });
      say(`scene ${at + 1}: ${made.ground.length} pictures of the ground`);
    } catch (error) {
      // The message could name a file of the art.
      say(
        `scene ${at + 1} is left out: ${error.message.split("\n")[0].replace(/\S*\/\S*/g, "…")}`,
      );
    }
  }
} finally {
  clearInterval(beat);
  await browser.close();
}
if (shown.length < LEAST)
  throw new Error(`only ${shown.length} scenes: no film`);
await fs.writeFile(
  path.join(out, "film.json"),
  JSON.stringify({ ...film_, scenes: shown, size: [W, H] }),
);
