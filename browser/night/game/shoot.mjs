/* global clearInterval, clearTimeout, console, document, fetch, localStorage, setInterval, setTimeout, window */
// Films the kept moments of the night in the real client, without its panels (docs/scale/nightly-film.md):
//   node night/game/shoot.mjs <folder of the stages> <folder of the map packages> <out> [start of the job]
// The way of the tournament's films: the whole map, pictures each twice as near, then the ground.
// Every moment has a server of its own. The log is public: it says counts and times, never a name or a path.
import { chromium } from "@playwright/test";
import { randomUUID } from "node:crypto";
import { spawn } from "node:child_process";
import fs from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { gameAssets } from "../../tests/game-assets.ts";
import { read } from "../story.js";
import { AROUND, best, FEW, forest, moved, STILLEST } from "./fights.js";
import { HIDE, ready, SHRINK } from "./looks.js";
import { LEAST, newPlace, next, timeline, said } from "./plan.js";
import { expose, installClock, samples } from "./step.js";
import { RATE } from "./cut.js";

const [stages, packages, out, start] = process.argv.slice(2);
const root = path.join(
  path.dirname(fileURLToPath(import.meta.url)),
  "../../..",
);
const PORT = 8_391;
const HOST = `http://127.0.0.1:${PORT}`;
const [W, H] = [1600, 900];
const GROUND = 0.75;
const SECONDS = 5;
const token = randomUUID();
/// Minutes after the start of the job when no scene begins any more, and when the one being filmed is
/// given up: GitHub ends the job after 350, and the cut and the upload come after this.
const [LAST_START, STOP] = [250, 300];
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

async function step(ticks, camera) {
  const answer = await fetch(HOST + "/match/step", {
    method: "POST",
    headers: {
      "content-type": "application/json",
      "x-aoeworld-admin-token": token,
    },
    body: JSON.stringify({ ticks, orders: 0, camera }),
  });
  if (!answer.ok) throw new Error("the arena could not step");
  return answer.json();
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

async function serve(folder, pack) {
  const server = spawn(path.join(root, "target/release/aoe-server"), [], {
    cwd: root,
    stdio: "ignore",
    env: {
      ...process.env,
      AOE_BIND: `127.0.0.1:${PORT}`,
      AOE_SCENARIO: "smoke",
      AOE_ARENA: "1",
      AOE_MATCH_TOKEN: token,
      AOE_FILM_MOMENT: path.resolve(stages, "moments", folder),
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

async function check(page, whole) {
  const status = await page.evaluate(ready, whole);
  if (status !== true) throw new Error(STOPPED);
}

async function picture(page, folder, name) {
  const whole = name === "whole";
  await check(page, whole);
  const bytes = await page.screenshot({ type: "jpeg", quality: 90 });
  await check(page, whole);
  await fs.writeFile(path.join(folder, name + ".jpg"), bytes);
}

async function open(browser, { x, y, zoom, name }, pack) {
  const page = await browser.newPage({ viewport: { width: W, height: H } });
  page.setDefaultTimeout(180_000);
  try {
    if (!pack) await gameAssets(page, true);
    if (name === "whole")
      await page.addInitScript(() => {
        // The ownership layer has the borders and names. Unit portraits
        // and the economy overlay would cover the territory they identify.
        const keys = [
          "armies",
          "economy",
          "threats",
          "resources",
          "roads",
          "buildings",
          "provinces",
        ];
        const custom = Object.fromEntries(keys.map((key) => [key, false]));
        custom.ownership = true;
        localStorage.setItem(
          "aoeworld.map-layers",
          JSON.stringify({ active: "Custom", custom }),
        );
      });
    await page.goto(
      `${HOST}/?play=1&spectate=1#x=${x}&y=${y}&zoom=${zoom}&renderer=webgl2`,
    );
    await page.addStyleTag({ content: HIDE });
    const waiting = await page.waitForFunction(ready, name === "whole");
    if ((await waiting.jsonValue()) !== true) throw new Error(STOPPED);
    await sleep(2500);
    await check(page, name === "whole");
    return page;
  } catch (error) {
    // Whitelist diagnostic fields. Never print a request, console message,
    // error text or picture from a page that may have loaded private art.
    const why = await page
      .evaluate(() => {
        const {
          connected,
          viewPainted,
          chunksPending,
          chunksFailed,
          frame,
          lod,
        } = document.querySelector("#scene")?.dataset ?? {};
        const { relief, terrainDraws, realmNames, holdingRuns, frameMs } =
          document.querySelector("#strategic-scene")?.dataset ?? {};
        const stop = document.querySelector("#game-error")?.dataset.clientStop;
        return {
          connected,
          viewPainted,
          chunksPending,
          chunksFailed,
          frame,
          lod,
          relief,
          terrainDraws,
          realmNames,
          holdingRuns,
          frameMs,
          stop,
        };
      })
      .catch(() => null);
    say("page unavailable " + JSON.stringify(why));
    await page.close();
    throw error;
  }
}

async function still(browser, view, folder, pack) {
  for (let attempt = 0; ; attempt++) {
    let page;
    try {
      page = await open(browser, view, pack);
      await picture(page, folder, view.name);
      return;
    } catch (error) {
      if (attempt) throw error;
    } finally {
      await page?.close();
    }
  }
}

async function battle(scene, trees, hz) {
  for (let n = 0; n <= 24; n++) {
    const now = await state();
    const fight = best(now.fights, scene.realms, scene, REACH, trees);
    if (fight) return fight;
    if (n < 24) {
      await step(5 * hz);
      await sleep(2100); // The shared spectator table lives for two seconds.
    }
  }
  throw new Error("no fight");
}

const camera = ({ x, y }) => ({
  x,
  y,
  across: W / 128 / GROUND,
  down: H / 64 / GROUND,
});

async function glance(page) {
  const shot = await page.screenshot({ type: "jpeg", quality: 80 });
  return page.evaluate(SHRINK, shot.toString("base64"));
}

// The very first step is still the untouched save, before any camera.
async function advance(place, phase) {
  const { tick, frame } = await step(1, camera(place));
  say(`${phase} ${tick} ${JSON.stringify(frame)}`);
  if (
    phase === "take" &&
    (frame.held ||
      frame.full !== frame.men ||
      frame.watched !== frame.men ||
      frame.step > 0.75)
  )
    throw new Error("a fight is still packed or a man jumped");
  return { tick, ...frame };
}

async function shootGround(browser, scene, place, folder, pack, hz, start) {
  const view = { x: place.x, y: place.y, zoom: GROUND, name: "ground" };
  const page = await open(browser, view, pack);
  try {
    const before = await glance(page);
    for (let i = 0; i < 6 * hz; i++) await advance(place, "settle");
    await sleep(1000);
    const moves = moved(before, await glance(page));
    const fighting = scene.kind === "battle";
    if (moves < STILLEST) throw new Error("an empty field");
    await page.evaluate(installClock);
    const ground = [];
    let first,
      last,
      steps = 0;
    for (const { at, steps: wanted } of samples(hz, RATE, SECONDS)) {
      while (steps < wanted) {
        const ms = (1000 * steps) / hz;
        await page.evaluate((ms) => window.filmAt(ms), ms);
        last = await advance(place, "take");
        first ??= last;
        await expose(page, last.tick, ms);
        steps++;
      }
      const counts = scene.realms.map((id) => first.fighters[id] ?? 0);
      if (fighting && Math.min(...counts) < FEW)
        throw new Error("too few fighting");
      await expose(page, last.tick, 1000 * (at + 1 / hz));
      const name = "g" + String(ground.length).padStart(4, "0");
      await picture(page, folder, name);
      if (!ground.length)
        await fs.copyFile(
          path.join(folder, name + ".jpg"),
          path.join(folder, "ground.jpg"),
        );
      ground.push({ file: name + ".jpg", at });
    }
    const counts = scene.realms.map((id) => first.fighters[id] ?? 0);
    if (fighting && scene.realms.some((id) => (last.fighters[id] ?? 0) < FEW))
      throw new Error("the fight was soon over");
    say(
      `${ground.length} pictures including the endpoint, ${SECONDS} s at ${RATE} fps`,
    );
    return { ground, view, say: said(scene, counts, first.tick - start) };
  } finally {
    await page.close();
  }
}
const filmed = [];

async function shoot(browser, scene, folder, pack) {
  const stop = await serve(scene.folder, pack);
  try {
    const { tick, tick_hz: hz } = await state();
    const middle = scene.tiles / 2;
    const whole = Math.min(
      W / scene.tiles / 128,
      (H * 0.94) / scene.tiles / 64,
    );
    const views = [{ x: middle, y: middle, zoom: whole, name: "whole" }];
    await still(browser, views[0], folder, pack);
    const map = { views, ground: [], say: said(scene) };
    if (scene.kind === "map" || scene.kind === "start") return map;
    const fighting = scene.kind === "battle";
    const place = fighting ? await battle(scene, await woods(), hz) : scene;
    await advance(place, "before-camera");
    for (const [dx, dy] of AROUND.slice(0, fighting ? 5 : 2)) {
      const at = { x: place.x + dx, y: place.y + dy };
      if (!newPlace(at, filmed)) continue;
      try {
        const take = await shootGround(
          browser,
          scene,
          at,
          folder,
          pack,
          hz,
          tick,
        );
        const way = [];
        for (let zoom = GROUND / 2; zoom > whole * 1.5; zoom /= 2) {
          const view = { ...at, zoom, name: "z" + zoom };
          await still(browser, view, folder, pack);
          way.unshift(view);
        }
        filmed.push(at);
        return {
          views: [...views, ...way, take.view],
          ground: take.ground,
          say: take.say,
        };
      } catch (error) {
        say("another angle needed: " + reason(error));
      }
    }
    if (fighting) throw new Error("no fight");
    return map;
  } finally {
    await stop();
  }
}

function reason(error) {
  const known = [
    STOPPED,
    "an empty field",
    "no fight",
    "too few fighting",
    "the fight was soon over",
    "a fight is still packed or a man jumped",
    "the arena could not step",
    "the server ended",
    "the server did not start",
  ];
  return known.includes(error.message)
    ? error.message
    : error.name === "TimeoutError"
      ? "timed out"
      : "capture failed";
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
    story = timeline(notes, moments, failed);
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
      say(`scene ${at + 1} (${scene.kind}) is left out: ${reason(error)}`);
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
