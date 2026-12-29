/* global console */
// Draws the film of the nightly game (docs/scale/nightly-film.md):
//   node night/film.mjs <notes.jsonl> <empty folder for the pictures> [every nth picture]
// or cuts the one shoot.mjs filmed in the game, when the first argument is the folder it filled.
// It also leaves `still.jpg` and `film.json` (what is played, for the site) beside that folder.
import { chromium } from "@playwright/test";
import fs from "node:fs/promises";
import path from "node:path";
import { Buffer } from "node:buffer";
import process from "node:process";
import { URL, fileURLToPath } from "node:url";

const [notes, out, every = "1"] = process.argv.slice(2);
const shots = (await fs.stat(notes)).isDirectory();
const here = path.dirname(fileURLToPath(import.meta.url));
const web = path.join(here, "../../web");
const types = {
  ".jpg": "image/jpeg",
  ".js": "text/javascript",
  ".json": "application/json",
  ".otf": "font/otf",
  ".ttf": "font/ttf",
};
const PAGE = `<!doctype html><canvas width="1280" height="720"></canvas>`;

/// The only files the page may ask for; nothing leaves this machine.
async function answer(route) {
  const { pathname } = new URL(route.request().url());
  if (pathname === "/")
    return route.fulfill({ contentType: "text/html", body: PAGE });
  if (pathname === "/notes")
    return route.fulfill({
      contentType: "text/plain",
      body: await fs.readFile(notes),
    });
  const file = pathname.startsWith("/web/")
    ? path.join(web, path.normalize(pathname.slice(4)))
    : shots && pathname.startsWith("/shots/")
      ? path.join(notes, path.normalize(pathname.slice(6)))
      : path.join(here, path.normalize(pathname));
  const contentType = types[path.extname(file)];
  if (!contentType) return route.abort();
  return route.fulfill({ contentType, body: await fs.readFile(file) });
}

const browser = await chromium.launch({ args: ["--no-sandbox"] });
try {
  const page = await browser.newPage();
  page.on("pageerror", (error) => console.error(error.message));
  await page.route("**/*", answer);
  await page.goto("http://night.film/");
  const film = await page.evaluate(
    async (from) => {
      globalThis.night = await import(from);
      return globalThis.night.start();
    },
    shots ? "/game/cut.js" : "/page.js",
  );
  await fs.mkdir(out, { recursive: true });
  const beside = path.dirname(path.resolve(out));
  const { name, day, under, still } = film;
  await fs.writeFile(
    path.join(beside, "film.json"),
    JSON.stringify({ name, day, under }),
  );
  const step = Number(every);
  for (let n = 0, file = 0; n < film.pictures; n += step, file++) {
    const picture = await page.evaluate(async (at) => {
      await globalThis.night.draw(at);
      return globalThis.document
        .querySelector("canvas")
        .toDataURL("image/jpeg", 0.92);
    }, n);
    const bytes = Buffer.from(
      picture.slice(picture.indexOf(",") + 1),
      "base64",
    );
    await fs.writeFile(
      path.join(out, `${String(file).padStart(5, "0")}.jpg`),
      bytes,
    );
    if (n <= still && still < n + step)
      await fs.writeFile(path.join(beside, "still.jpg"), bytes);
  }
  console.log(`night film: ${film.pictures} pictures of ${film.name}`);
} finally {
  await browser.close();
}
