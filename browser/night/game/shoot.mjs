/* global atob, Blob, clearInterval, clearTimeout, console, createImageBitmap, document, fetch, OffscreenCanvas, performance, setInterval, setTimeout, URL, window */
// Films the kept moments of the night in the real client, with its interface (docs/scale/nightly-film.md):
//   node night/game/shoot.mjs <folder of the stages> <folder of the map packages> <out> [start of the job]
// The way of the tournament's films: the whole map, pictures each twice as near, then the ground.
// Every moment has a server of its own. The log is public: it says counts and times, never a name or a path.
import { chromium } from "@playwright/test";
import { Buffer } from "node:buffer";
import { spawn } from "node:child_process";
import fs from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { gameAssets } from "../../tests/game-assets.ts";
import { read } from "../story.js";
import {
  AROUND,
  best,
  FEW,
  forest,
  inView,
  LIVELY,
  men,
  moved,
  seconds,
  steady,
  STILLEST,
} from "./fights.js";
import { HIDE, NO_CLOCK, NO_NOTICE, NO_TABLE, SMALL_TABLE } from "./looks.js";
import { LEAST, next, plan, said } from "./plan.js";

const [stages, packages, out, start] = process.argv.slice(2);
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
const SLOW = 0.1;
/// Seconds of the game filmed of one moment.
const SECONDS = 8;
/// Seconds of the game in which the best of a battle is looked for, and the steps.
const LOOK = 120;
const STEP = 5;
/// Minutes after the start of the job when no scene begins any more, and when the one being filmed is
/// given up: GitHub ends the job after 350, and the cut and the upload come after this.
const [LAST_START, STOP] = [200, 260];
/// Tiles round the middle of a battle in which its fights are.
const REACH = 72;
const STOPPED = "the page stopped";
const began = Date.now();
/// Minutes since the job began: its first step wrote down the second.
const minutes = () => (Date.now() - (Number(start) * 1000 || began)) / 60_000;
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

const state = async () => (await fetch(`${HOST}/spectate`)).json();

/// Runs the paused game to `tick`; back, it starts again from its save.
async function reach(tick) {
  await post("/spectate/seek", { tick });
  let [seen, since] = [-1, Date.now()];
  for (;;) {
    const now = await state();
    if (now.recorded?.differs_at != null)
      throw new Error("the server plays another game");
    // The table of the server is up to two seconds old; ten ticks more are no other fight.
    if (now.tick >= tick && now.tick < tick + 10) return now;
    if (now.tick !== seen) [seen, since] = [now.tick, Date.now()];
    if (Date.now() - since > 120_000) throw new Error("the game stands");
    await sleep(500);
  }
}

/// The trees of the map this server plays: it answers for no other one.
async function woods() {
  const files = (await fs.readdir(packages)).filter((one) =>
    one.endsWith(".json"),
  );
  for (const end = Date.now() + 60_000; Date.now() < end; await sleep(2_000))
    for (const file of files) {
      const map = path.basename(file, ".json");
      const answer = await fetch(`${HOST}/maps/${map}/resources`);
      if (answer.ok) return forest(new Uint32Array(await answer.arrayBuffer()));
    }
  say("the trees are not known: a fight may stand behind some");
  return new Map();
}

/// Goes to the best fight of a kept battle: a great one in the open at once, a smaller one only when
/// no better comes. Its place, and the state of the game there.
async function battle(scene, trees) {
  let now = await state();
  const from = now.tick;
  let found;
  for (let step = 0; ; step++) {
    const one = best(now.fights, scene.realms, scene, REACH, trees);
    if (one && !(found?.worth >= one.worth)) found = { ...one, tick: now.tick };
    if (found?.worth >= 80 * (1 - step / 22) || step * STEP >= LOOK) break;
    now = await reach(from + (step + 1) * STEP * now.tick_hz);
  }
  if (!found) throw new Error("nobody fights any more");
  if (found.tick !== now.tick) await reach(found.tick);
  return { ...found, later: found.tick - from };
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

/// Why a page never got ready: its state, what it wrote and asked for in vain, and a small picture. Once
/// a night. The log is public: with the original art it gets neither the picture nor any words.
let told = false;
async function tell(page, heard, open) {
  if (told) return;
  told = true;
  const state = await page
    .evaluate(() => {
      const seen = document.querySelector("#scene").dataset;
      const { connected, viewPainted, chunksPending, chunksFailed } = seen;
      const { frame, lod } = seen;
      const stop = document.querySelector("#game-error").dataset.clientStop;
      const all = { connected, viewPainted, chunksPending, chunksFailed };
      return { ...all, frame, lod, stop };
    })
    .catch(() => "the page does not answer");
  say(`the page is not ready: ${JSON.stringify(state)}`);
  say(`it said ${heard.size} things`);
  if (!open) return;
  for (const line of [...heard].slice(0, 20)) say(line);
  const small = await page
    .screenshot({ type: "jpeg", quality: 40, timeout: 60_000 })
    .catch(() => null);
  if (small) console.log(`picture: ${small.toString("base64")}`);
}

/// A page that looks at one place. Its clock can run slowly, as the game does while it is filmed.
async function open(browser, { x, y }, zoom) {
  const page = await browser.newPage({ viewport: { width: W, height: H } });
  page.setDefaultTimeout(300_000);
  const heard = new Set();
  page.on("pageerror", (error) => heard.add(`error: ${error.message}`));
  page.on("console", (line) => heard.add(`${line.type()}: ${line.text()}`));
  page.on("response", (answer) => {
    if (answer.status() >= 400)
      heard.add(`${answer.status()} ${new URL(answer.url()).pathname}`);
  });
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
    // What the interface shows for a time stays as long in the film as in the game.
    const wait = window.setTimeout.bind(window);
    window.setTimeout = (work, ms = 0, ...rest) =>
      wait(work, ms / rate, ...rest);
    window.requestAnimationFrame = (draw) => next((at) => draw(slowed(at)));
  });
  // The page does not start without art: a trial gets the made-up one of the browser tests.
  if (!pack) await gameAssets(page, true);
  await page.goto(
    `${HOST}/?play=1&spectate=1#x=${x}&y=${y}&zoom=${zoom}&renderer=webgl2`,
  );
  const ready = () => {
    const seen = document.querySelector("#scene")?.dataset;
    if (document.querySelector("#game-error")?.dataset.clientStop)
      return "stopped";
    return (
      seen?.connected === "true" &&
      seen.viewPainted === "true" &&
      !Number(seen.chunksPending)
    );
  };
  try {
    const seen = await page.waitForFunction(ready);
    if ((await seen.jsonValue()) === "stopped") throw new Error(STOPPED);
  } catch (error) {
    await tell(page, heard, !pack);
    await page.close();
    throw error;
  }
  // The colours of the land come after the marks on it; a map without them is still a picture.
  const coloured = () =>
    document.querySelector("#scene").dataset.lod === "sprites" ||
    document.querySelector('[data-relief="source-shaded"]');
  await page
    .waitForFunction(coloured, null, { timeout: 60_000 })
    .catch(() => say("the land of the map has no colours yet"));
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
  await page.addStyleTag({ content: NO_NOTICE });
  if (!scene.clock) await page.addStyleTag({ content: NO_CLOCK });
  if (at.interface) {
    await page.addStyleTag({ content: SMALL_TABLE });
    await page.evaluate(() => (document.body.dataset.filming = "true"));
    await picture(page, folder, at.interface);
  }
  const hidden = await page.addStyleTag({ content: HIDE });
  await sleep(400);
  await picture(page, folder, at.name);
  await hidden.evaluate((style) => style.remove());
  return page;
}

/// The middle of the picture in small, as pixels.
async function glance(page) {
  const shot = await page.screenshot({ type: "jpeg", quality: 80 });
  return page.evaluate(async (text) => {
    const bytes = Uint8Array.from(atob(text), (one) => one.charCodeAt(0));
    const image = await createImageBitmap(new Blob([bytes]));
    const pen = new OffscreenCanvas(240, 180).getContext("2d");
    const [w, h] = [image.width, image.height];
    pen.drawImage(image, w / 5, h / 6, w / 2, (h * 2) / 3, 0, 0, 240, 180);
    return [...pen.getImageData(0, 0, 240, 180).data];
  }, shot.toString("base64"));
}

/// The place in the `fight` where most of the picture moves; none is shown where hardly anybody does.
async function aim(browser, fight, tiles) {
  let found = { ...fight, moves: -1 };
  const inside = (at) => Math.min(tiles - 2, Math.max(2, at));
  for (const [dx, dy] of AROUND) {
    const at = { x: inside(fight.x + dx), y: inside(fight.y + dy) };
    const page = await open(browser, at, GROUND);
    await page.addStyleTag({ content: HIDE });
    await sleep(400);
    const before = await glance(page);
    await post("/match/pause", { paused: false });
    await sleep(700);
    await post("/match/pause", { paused: true });
    await sleep(1_500); // the runner draws the last step late
    const moves = moved(before, await glance(page));
    await page.close();
    if (moves > found.moves) found = { ...fight, ...at, moves };
    if (moves >= LIVELY) break;
  }
  say(`${(found.moves * 100).toFixed(1)} % of the picture moves`);
  if (found.moves < STILLEST) throw new Error("an empty field");
  return found;
}

/// Every new picture of the ground while the game runs, with its time.
async function film(page, folder) {
  const cdp = await page.context().newCDPSession(page);
  await page.addStyleTag({ content: NO_TABLE });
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
  const time = async () =>
    seconds(await page.locator("#game-clock").textContent());
  const before = await time();
  await post("/match/speed", { percent: SLOW * 100 });
  await cdp.send("Animation.enable");
  await cdp.send("Animation.setPlaybackRate", { playbackRate: SLOW });
  await page.evaluate((slow) => window.filmAt(slow), SLOW);
  await cdp.send("Page.startScreencast", { format: "jpeg", quality: 90 });
  await post("/match/pause", { paused: false });
  await sleep((SECONDS * 1000) / SLOW);
  await cdp.send("Page.stopScreencast");
  await post("/match/pause", { paused: true });
  await Promise.all(writes);
  const times = steady(
    list.map(({ at }) => at),
    SLOW,
  );
  const ground = list.map(({ file }, n) => ({ file, at: times[n] }));
  const played = (await time()) - before;
  say(`${list.length} pictures of the ground, ${played} s of the game`);
  if (list.length < 8 || played < SECONDS / 2 || times.at(-1) < SECONDS / 2)
    throw new Error("the ground was hardly drawn");
  return ground;
}

async function shoot(browser, scene, folder, pack) {
  const stop = await serve(scene.folder, pack);
  const pages = [];
  try {
    await post("/match/pause", { paused: true });
    const fight = scene.realms.length && (await battle(scene, await woods()));
    if (fight) await post("/match/pause", { paused: true });
    const place = fight ? await aim(browser, fight, scene.tiles) : scene;
    const middle = scene.tiles / 2;
    const whole = Math.min(
      W / scene.tiles / 128,
      (H * 0.94) / scene.tiles / 64,
    );
    const views = [
      { x: middle, y: middle, zoom: whole, name: "whole", interface: "map" },
    ];
    for (let zoom = GROUND; zoom > whole * 1.5; zoom /= 2)
      views.splice(1, 0, {
        x: place.x,
        y: place.y,
        zoom,
        name: `z${zoom}`,
      });
    for (const view of views) {
      // A page that stopped while it loaded is opened once more.
      const page = await look(browser, scene, view, folder).catch(() =>
        look(browser, scene, view, folder),
      );
      pages.push(page);
      if (view.zoom !== GROUND) await pages.pop().close();
    }
    const ground = await film(pages[0], folder);
    if (!fight) return { views, ground, say: said(scene) };
    // The film must not name a battle that its pictures do not show.
    await sleep(2_100);
    const { fights } = await state();
    const left = inView(fights, scene.realms, [place, fight], GROUND, W, H);
    if (Math.min(...left) < FEW) throw new Error("the fight was soon over");
    const say = said(scene, men(fight, scene.realms), fight.later);
    return { views, ground, say };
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
const notes = read(await fs.readFile(path.join(stages, "notes.jsonl"), "utf8"));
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
say(
  `${moments.length} moments kept, ${pack ? "the game's own" : "made-up"} art`,
);
const [made, failed] = [new Map(), new Set()];
/// The last scene waited in vain for its page: twice in a row is no matter of the scene, and ends it.
let waited = false;
let story;
/// The film of the scenes that are done, in time order, as soon as they are enough: whatever ends the
/// filming, these can be cut.
async function save() {
  const scenes = story.scenes
    .filter(({ folder }) => made.has(folder))
    .map((scene) => ({ ...scene, ...made.get(scene.folder) }));
  if (scenes.length < LEAST) return;
  const file = path.join(out, "film.json");
  const film = JSON.stringify({ ...story, scenes, size: [W, H] });
  await fs.writeFile(`${file}.new`, film);
  await fs.rename(`${file}.new`, file);
}
const beat = setInterval(() => say("filming"), 300_000);
const stop = setTimeout(
  () => {
    say("the time is up in the middle of a scene");
    process.exit(made.size < LEAST ? 1 : 0);
  },
  Math.max(0, STOP - minutes()) * 60_000,
);
try {
  for (;;) {
    story = plan(notes, moments, failed);
    const scene = next(story.scenes, made);
    if (!scene) break;
    if (minutes() > LAST_START) {
      say("the time is up: the film is made of the scenes it has");
      break;
    }
    const at = made.size + failed.size;
    const folder = path.join(out, String(at));
    await fs.mkdir(folder);
    try {
      made.set(scene.folder, {
        ...(await shoot(browser, scene, folder, pack)),
        at,
      });
      waited = false;
      await save();
      say(`scene ${at + 1} (${scene.kind}) is filmed`);
    } catch (error) {
      failed.add(scene.folder);
      const vain = error.name === "TimeoutError" || error.message === STOPPED;
      const same = waited && vain;
      waited = vain;
      // The message could name a file of the art.
      say(
        `scene ${at + 1} (${scene.kind}) is left out: ${error.message.split("\n")[0].replace(/\S*\/\S*/g, "…")}`,
      );
      if (same) {
        say("two scenes in a row waited in vain: no more are tried");
        break;
      }
    }
  }
} finally {
  clearInterval(beat);
  clearTimeout(stop);
  await browser.close();
}
if (made.size < LEAST) throw new Error(`only ${made.size} scenes: no film`);
