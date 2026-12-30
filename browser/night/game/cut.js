/* global createImageBitmap, document, fetch, FontFace, OffscreenCanvas */
// Cuts the film of the night out of the pictures of shoot.mjs, one exact picture after the other: a
// title, then for every moment the whole map, the way down and the ground, and one sentence over
// all three. The pacing and the way down are those of the tournament's films.
import { LEAST } from "./plan.js";

export const RATE = 25;
const TITLE = 4;
const MAP = 2;
const DOWN = 1.8;
const LAST = 3;
/// Seconds in which one scene goes over into the next, and the interface comes and goes.
const FADE = 0.5;

const ease = (u) => u * u * (3 - 2 * u);
const clamp = (u) => Math.max(0, Math.min(1, u));

/// The parts of the film in seconds: `kind`, the scene's place in the list, and how long.
export function parts(scenes) {
  const all = [{ kind: "title", scene: 0, long: TITLE }];
  for (const [scene, { ground, kind }] of scenes.entries()) {
    const end = scene === scenes.length - 1 && kind !== "end" ? LAST : 0;
    all.push({ kind: "map", scene, long: MAP });
    if (!ground.length) continue;
    all.push({ kind: "down", scene, long: DOWN });
    all.push({ kind: "ground", scene, long: ground.at(-1).at, still: end });
  }
  return all;
}

export const pictures = (all) =>
  Math.round(
    RATE * all.reduce((sum, part) => sum + part.long + (part.still ?? 0), 0),
  );

/// The part picture `n` lies in, and the seconds since it began.
export function find(all, n) {
  let t = n / RATE;
  for (const part of all) {
    const long = part.long + (part.still ?? 0);
    if (t < long) return { part, t };
    t -= long;
  }
  const part = all.at(-1);
  return { part, t: part.long + (part.still ?? 0) };
}

/// The two pictures of the ground round second `t`, and how far it is between them.
export function between(ground, t) {
  let b = ground.findIndex((one) => one.at > t);
  if (b < 0) b = ground.length - 1;
  const a = Math.max(0, b - 1);
  const span = ground[b].at - ground[a].at;
  return { a, b, on: span ? clamp((t - ground[a].at) / span) : 0 };
}

/// Where a picture taken at `own` lies in the frame while the camera is at `now`: its scale and
/// the place of its middle, from the middle of the frame, in the pictures' own pixels.
export function lay(own, now) {
  const [x, y] = [own.x - now.x, own.y - now.y];
  return {
    scale: now.zoom / own.zoom,
    x: (x - y) * 64 * now.zoom,
    y: (x + y) * 32 * now.zoom,
  };
}

/// The camera at `u` of the way down: near at once, then ever nearer.
export function camera(views, u) {
  const [from, to] = [views[0], views.at(-1)];
  const zoom = from.zoom * (to.zoom / from.zoom) ** ease(u);
  const moved = Math.min(1, ease(u) * 1.6);
  return {
    x: from.x + (to.x - from.x) * moved,
    y: from.y + (to.y - from.y) * moved,
    zoom,
  };
}

let pen, film, all, W, H;
const kept = new Map();

async function image(scene, name) {
  const at = `/shots/${film.scenes[scene].at}/${name}`;
  if (!kept.has(at)) {
    if (kept.size > 24) {
      const old = kept.keys().next().value;
      kept.get(old).close();
      kept.delete(old);
    }
    const answer = await fetch(at);
    kept.set(at, await createImageBitmap(await answer.blob()));
  }
  return kept.get(at);
}

/// A picture with soft edges, so that a nearer one lies on a farther one without a frame.
function soft(picture) {
  const canvas = new OffscreenCanvas(W, H);
  const on = canvas.getContext("2d");
  on.filter = "blur(24px)";
  on.fillRect(60, 60, W - 120, H - 120);
  on.filter = "none";
  on.globalCompositeOperation = "source-in";
  on.drawImage(picture, 0, 0, W, H);
  return canvas;
}

function put(picture, { scale, x, y }) {
  const [w, h] = [W * scale, H * scale];
  pen.drawImage(picture, W / 2 + x - w / 2, H / 2 + y - h / 2, w, h);
}

async function down(at, u) {
  const { views } = film.scenes[at];
  const now = camera(views, u);
  pen.fillStyle = "#292929";
  pen.fillRect(0, 0, W, H);
  for (const [n, view] of views.entries()) {
    if (n && view.zoom >= now.zoom * 2) break;
    const picture = await image(at, `${view.name}.jpg`);
    const sharp = n === 0 || view.zoom <= now.zoom * 1.001;
    put(sharp ? picture : soft(picture), lay(view, now));
  }
}

async function over(at, name, alpha) {
  pen.globalAlpha = clamp(alpha);
  pen.drawImage(await image(at, name), 0, 0, W, H);
  pen.globalAlpha = 1;
}

function sentence(text, alpha) {
  pen.save();
  pen.globalAlpha = clamp(alpha);
  pen.font = "bold 34px Libertine";
  pen.textAlign = "center";
  pen.textBaseline = "middle";
  const wide = Math.min(W - 80, pen.measureText(text).width + 56);
  const y = H * 0.8;
  pen.beginPath();
  pen.roundRect((W - wide) / 2, y - 32, wide, 64, 10);
  pen.fillStyle = "rgba(16, 13, 9, 0.84)";
  pen.fill();
  pen.strokeStyle = "rgb(150, 118, 62)";
  pen.lineWidth = 2;
  pen.stroke();
  pen.fillStyle = "rgb(255, 240, 205)";
  pen.fillText(text, W / 2, y, W - 120);
  pen.restore();
}

function title(u) {
  pen.fillStyle = "rgba(0, 0, 0, 0.6)";
  pen.fillRect(0, 0, W, H);
  pen.globalAlpha = clamp(Math.min(u * 6, (1 - u) * 6));
  pen.textAlign = "center";
  pen.fillStyle = "rgb(255, 226, 160)";
  pen.font = "84px Cinzel";
  pen.fillText(film.title, W / 2, H / 2 - 30, W - 120);
  pen.fillStyle = "rgb(240, 228, 200)";
  pen.font = "34px Libertine";
  pen.fillText(film.under, W / 2, H / 2 + 50, W - 120);
  pen.font = "24px Libertine";
  pen.fillText("Place names by GeoNames · CC BY 4.0", W / 2, H - 50);
  pen.globalAlpha = 1;
}

/// Draws picture `n`; the promise ends when it stands on the canvas.
export async function draw(n) {
  const { part, t } = find(all, n);
  const at = part.scene;
  if (part.kind === "title") {
    pen.globalAlpha = 1;
    const scale = 1 + 0.1 * (1 - ease(t / part.long));
    put(await image(at, "whole.jpg"), { scale, x: 0, y: 0 });
    title(t / part.long);
  } else if (part.kind === "map") {
    await over(at, "whole.jpg", 1);
    if (at && t < FADE) {
      const { ground } = film.scenes[at - 1];
      await over(at - 1, ground.at(-1)?.file ?? "whole.jpg", 1 - t / FADE);
    }
    sentence(film.scenes[at].say, t / FADE);
  } else if (part.kind === "down") {
    await down(at, t / part.long);
    sentence(film.scenes[at].say, 1);
  } else {
    const { ground, views, say } = film.scenes[at];
    const { a, b, on } = between(ground, t);
    await over(at, ground[a].file, 1);
    await over(at, ground[b].file, on);
    if (t < FADE) await over(at, `${views.at(-1).name}.jpg`, 1 - t / FADE);
    sentence(say, part.still ? 1 : (part.long - t) / FADE);
  }
}

/// A picture that is black, empty or still loading has almost one colour in its middle.
export function empty(pixels) {
  let [sum, square, black] = [0, 0, 0];
  const count = pixels.length / 4;
  for (let i = 0; i < pixels.length; i += 4) {
    const light = (pixels[i] + pixels[i + 1] + pixels[i + 2]) / 3;
    sum += light;
    square += light * light;
    if (light < 14) black++;
  }
  const spread = Math.sqrt(Math.max(0, square / count - (sum / count) ** 2));
  return black / count > 0.3 || spread < 4;
}

/// Each source picture, before any title, zoom or cross-fade can hide it.
export const looked = ({ views, ground }) => [
  ...views.map(({ name }) => `${name}.jpg`),
  ...ground.map(({ file }) => file),
];

// Look for a band of #651e1e near the top. Allow for JPEG colour drift
// and require several rows so a red unit or border cannot trip the check.
function banner({ width, height, data }) {
  let rows = 0;
  for (let y = 0; y < height; y++) {
    let run = 0;
    for (let x = 0; x < width; x++) {
      const i = 4 * (y * width + x);
      const red =
        Math.abs(data[i] - 101) < 20 &&
        Math.abs(data[i + 1] - 30) < 18 &&
        Math.abs(data[i + 2] - 30) < 18;
      run = red ? run + 1 : 0;
      if (run >= width / 6) break;
    }
    rows = run >= width / 6 ? rows + 1 : 0;
    if (rows >= 3) return true;
  }
  return false;
}

export function inspect(top, middle, map) {
  if (banner(top)) throw new Error("night film refused: warning banner");
  if (empty(middle.data)) throw new Error("night film refused: empty view");
  if (!map) return;
  // Icons passed the contrast check over missing land in Thrace, but
  // 36–40% was dark grey (#292929 or #383e3c), against 1–2% with land.
  const { width, height, data } = middle;
  const { x, y, zoom, tiles } = map;
  let grey = 0,
    light = 0,
    count = 0;
  // Invert lay() around the centre of the crop. Close to a corner, most
  // of the rectangle can be the grey surround outside the world.
  for (let row = 0; row < height; row++) {
    const down = (row + 0.5 - height / 2) / (64 * zoom);
    for (let col = 0; col < width; col++) {
      const across = (col + 0.5 - width / 2) / (128 * zoom);
      const u = x + down + across,
        v = y + down - across;
      if (!(u >= 0 && u < tiles && v >= 0 && v < tiles)) continue;
      count++;
      const i = 4 * (row * width + col);
      const r = data[i],
        g = data[i + 1],
        b = data[i + 2];
      const high = Math.max(r, g, b);
      if (high < 80 && high - Math.min(r, g, b) < 20) grey++;
      light += r + g + b;
    }
  }
  if (!count || grey > count / 4 || light < 70 * 3 * count)
    throw new Error("night film refused: dark map");
}

export async function inspectScenes(scenes, read) {
  for (const [at, scene] of scenes.entries()) {
    const world = scene.views[0];
    if (world?.name !== "whole")
      throw new Error("night film refused: missing map");
    for (const [index, name] of looked(scene).entries()) {
      const { top, middle } = await read(at, name);
      const view = scene.views[index];
      // shoot.mjs centres the whole view at half the map's side.
      const map = view &&
        view.name !== "ground" && { ...view, tiles: 2 * world.x };
      try {
        inspect(top, middle, map);
      } catch (error) {
        throw new Error(
          `${error.message} in scene ${at + 1}, picture ${index + 1}`,
          { cause: error },
        );
      }
    }
  }
}

export async function start() {
  film = await (await fetch("/shots/film.json")).json();
  [W, H] = film.size;
  const canvas = document.querySelector("canvas");
  [canvas.width, canvas.height] = [W, H];
  pen = canvas.getContext("2d", { willReadFrequently: true });
  pen.imageSmoothingQuality = "high";
  for (const [name, file] of [
    ["Cinzel", "cinzel.ttf"],
    ["Libertine", "LinLibertine_RZ.otf"],
  ])
    document.fonts.add(
      await new FontFace(name, `url(/web/fonts/${file})`).load(),
    );
  // Reject the entire cut before producing any output, even when
  // shoot.mjs left a partial film.json after reaching its time limit.
  if (film.scenes.length < LEAST)
    throw new Error(`only ${film.scenes.length} scenes`);
  await inspectScenes(film.scenes, async (at, name) => {
    await over(at, name, 1);
    return {
      top: pen.getImageData(0, 0, W, H / 4),
      middle: pen.getImageData(W / 4, H / 4, W / 2, H / 2),
    };
  });
  all = parts(film.scenes);
  const battle = film.scenes.findIndex((scene) => scene.kind === "battle");
  const featured =
    battle >= 0
      ? battle
      : film.scenes.findIndex((scene) => scene.ground.length);
  if (featured < 0) throw new Error("no moving scene survived the cut");
  const still = all.findIndex(
    ({ kind, scene }) => kind === "ground" && scene === featured,
  );
  const { name, day, under } = film;
  return {
    name,
    day,
    under,
    pictures: pictures(all),
    still: pictures(all.slice(0, still)) + 2 * RATE,
  };
}
