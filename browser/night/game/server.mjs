/* global fetch, setTimeout */
// One isolated arena per moment. Its short-lived key never reaches the page.
import { randomUUID } from "node:crypto";
import { spawn } from "node:child_process";
import fs from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
export const token = randomUUID();
const root = path.join(
  path.dirname(fileURLToPath(import.meta.url)),
  "../../..",
);
const PORT = 8_391;
export const HOST = `http://127.0.0.1:${PORT}`;
/// The base pack of the art: the only one that links to the buildings and the civilisations. None
/// at all is a trial with the client's own made-up art.
export async function basePack() {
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

export async function serve(folder, pack, stages, packages) {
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
