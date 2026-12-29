/* global document, fetch, atob, OffscreenCanvas, ImageData, FontFace */
// Draws one picture of the film after the other: the water and heights of the land as the game's own
// small map shows it, who holds what, where soldiers stand and fight, a chart
// and the five realms the story is about. Nothing here is original game art.
import {
  MINIMAP_CLASSES,
  MINIMAP_HEADER_BYTES,
  decodeMinimap,
} from "/web/minimap.js";
import { clock, read, schedule, story } from "./story.js";

export const WIDTH = 1280;
export const HEIGHT = 720;
export const RATE = 25;
const TITLE = 3 * RATE;
const PLAY = 64 * RATE;
const CLOSE = 6 * RATE;
export const PICTURES = TITLE + PLAY + CLOSE;

const GOLD = "#ffe2a0";
const TEXT = "#fff0cd";
const DIM = "#c8bca0";
const PANEL = "rgba(16,13,9,.82)";
const RIM = "rgba(150,118,62,.9)";
/// The map as a diamond, as in the game: its middle, half its width and height.
const MIDDLE = [WIDTH / 2 + 20, HEIGHT / 2];
const HALF = [612, 344];

const canvas = document.querySelector("canvas");
const pen = canvas.getContext("2d");
let film;

const place = (x, y, side) => [
  MIDDLE[0] + ((x - y) / side) * HALF[0],
  MIDDLE[1] + ((x + y) / side - 1) * HALF[1],
];

/// Lays a square picture of the map on the diamond.
function lay(picture, alpha = 1) {
  const side = picture.width;
  pen.save();
  pen.globalAlpha = alpha;
  pen.transform(
    HALF[0] / side,
    HALF[1] / side,
    -HALF[0] / side,
    HALF[1] / side,
    MIDDLE[0],
    MIDDLE[1] - HALF[1],
  );
  pen.drawImage(picture, 0, 0);
  pen.restore();
}

/// The notes call all land grass, since they may not say what grows there: a dry, neutral tone
/// claims neither meadow nor desert.
const UNKNOWN = MINIMAP_CLASSES.findIndex(([name]) => name === "dry grass");

function land(base64) {
  const bytes = Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0));
  for (let at = MINIMAP_HEADER_BYTES; at < bytes.length; at++)
    if ((bytes[at] & 15) === 0) bytes[at] |= UNKNOWN;
  const raster = decodeMinimap(bytes.buffer);
  if (!raster) throw new Error("the notes hold no land");
  const picture = new OffscreenCanvas(raster.samples, raster.samples);
  picture
    .getContext("2d")
    .putImageData(
      new ImageData(raster.rgba, raster.samples, raster.samples),
      0,
      0,
    );
  return picture;
}

/// Who holds each square, followed note by note.
class Holdings {
  constructor(columns, colours) {
    this.columns = columns;
    this.colours = colours;
    this.owner = new Int32Array(columns * columns).fill(-1);
    this.next = 0;
    this.picture = new OffscreenCanvas(columns, columns);
  }
  to(notes, at) {
    if (this.next > at + 1) throw new Error("the film goes forward only");
    if (this.next === at + 1) return;
    for (; this.next <= at; this.next++) {
      const note = notes[this.next];
      if (note.whole) this.owner.fill(-1);
      for (const [cell, owner] of note.land) this.owner[cell] = owner;
    }
    const image = new ImageData(this.columns, this.columns);
    for (const [cell, owner] of this.owner.entries())
      if (owner >= 0) image.data.set([...this.colours[owner], 235], cell * 4);
    this.picture.getContext("2d").putImageData(image, 0, 0);
  }
}

const css = (colour, alpha = 1) => `rgba(${colour.join(",")},${alpha})`;
/// A realm's colour, light enough to read on the dark panel.
const light = (colour) =>
  colour.map((value) => Math.min(255, Math.round(70 + value * 0.75)));

function panel(x, y, width, height) {
  pen.beginPath();
  pen.roundRect(x, y, width, height, 8);
  pen.fillStyle = PANEL;
  pen.fill();
  pen.lineWidth = 1.5;
  pen.strokeStyle = RIM;
  pen.stroke();
}

function write(
  text,
  x,
  y,
  size,
  colour,
  { bold = false, align = "left", font = "Libertine" } = {},
) {
  pen.font = `${bold ? "bold " : ""}${size}px ${font}`;
  pen.textAlign = align;
  pen.textBaseline = "middle";
  pen.fillStyle = colour;
  pen.fillText(text, x, y);
}

function map(at, u) {
  const { notes, head, holdings, picture, colours } = film;
  const note = notes[at];
  const middle = (cell) => [
    (cell % head.columns) + 0.5,
    Math.floor(cell / head.columns) + 0.5,
  ];
  pen.fillStyle = "#15120d";
  pen.fillRect(0, 0, WIDTH, HEIGHT);
  pen.imageSmoothingEnabled = true;
  lay(picture);
  holdings.to(notes, at);
  pen.save();
  // Towns grow and break off square by square: a little blur makes ground of them.
  pen.filter = "blur(2.5px)";
  lay(holdings.picture, 0.8);
  pen.restore();
  for (const [cell, owner, men] of note.men) {
    const [x, y] = place(...middle(cell), head.columns);
    const size = Math.min(7, 0.9 + Math.sqrt(men) * 0.42);
    pen.beginPath();
    pen.arc(x, y, size, 0, 7);
    pen.fillStyle = css(light(colours[owner]));
    pen.fill();
    pen.lineWidth = 0.8;
    pen.strokeStyle = "rgba(0,0,0,.7)";
    pen.stroke();
  }
  for (const [cell, men] of note.fights) {
    if (men < 6) continue;
    const [x, y] = place(...middle(cell), head.columns);
    const size = Math.min(22, 5 + Math.sqrt(men) * 1.1);
    pen.beginPath();
    pen.arc(x, y, size, 0, 7);
    pen.lineWidth = 2;
    pen.strokeStyle = `rgba(255,${120 + 60 * Math.sin(u * 900)},40,.85)`;
    pen.stroke();
  }
}

/// The names of the story's realms, on their ground.
function names(at) {
  const { holdings, head, told, colours } = film;
  const taken = [];
  for (const realm of told.cast) {
    if (told.score.get(realm)[at] === 0) continue;
    let [x, y, count] = [0, 0, 0];
    for (const [cell, owner] of holdings.owner.entries())
      if (owner === realm) {
        x += (cell % head.columns) + 0.5;
        y += Math.floor(cell / head.columns) + 0.5;
        count++;
      }
    if (count === 0) continue;
    const [left, own] = place(x / count, y / count, head.columns);
    // Two names never lie on each other: the later one goes below.
    let top = own;
    while (
      taken.some(([a, b]) => Math.abs(a - left) < 110 && Math.abs(b - top) < 20)
    )
      top += 4;
    taken.push([left, top]);
    pen.lineWidth = 4;
    pen.strokeStyle = "rgba(10,8,5,.85)";
    pen.font = "bold 19px Libertine";
    pen.textAlign = "center";
    pen.textBaseline = "middle";
    pen.lineJoin = "round";
    pen.strokeText(told.name(realm), left, top);
    write(told.name(realm), left, top, 19, css(light(colours[realm])), {
      bold: true,
      align: "center",
    });
  }
}

function chart(at) {
  const { told, notes, colours } = film;
  const [x, y, width, height] = [24, HEIGHT - 238, 372, 214];
  panel(x, y, width, height);
  write("Strength of each realm", x + 14, y + 19, 17, DIM);
  write(clock(notes[at].tick), x + width - 14, y + 19, 22, GOLD, {
    bold: true,
    align: "right",
  });
  const end = notes.length - 1;
  const [left, right, low, high] = [
    x + 14,
    x + width - 110,
    y + height - 14,
    y + 42,
  ];
  const across = (n) => left + ((right - left) * n) / end;
  const up = (value) => low - ((low - high) * value) / film.most;
  const step = Math.max(1, Math.floor(end / 280));
  const line = (realm, colour, wide) => {
    const score = told.score.get(realm);
    pen.beginPath();
    for (let n = 0; n <= at; n += step) pen.lineTo(across(n), up(score[n]));
    pen.lineTo(across(at), up(score[at]));
    pen.strokeStyle = colour;
    pen.lineWidth = wide;
    pen.lineJoin = "round";
    pen.stroke();
  };
  for (const realm of told.score.keys())
    if (!told.cast.includes(realm)) line(realm, "rgba(190,180,160,.16)", 1);
  const ends = told.cast.map((realm) => {
    line(realm, css(light(colours[realm])), 2.6);
    return { realm, y: up(told.score.get(realm)[at]) };
  });
  ends.sort((a, b) => b.y - a.y);
  let free = low;
  for (const { realm, y: own } of ends) {
    free = Math.min(free - 17, own);
    const dead = told.score.get(realm)[at] === 0 ? " †" : "";
    write(
      told.name(realm) + dead,
      across(at) + 7,
      free,
      15,
      css(light(colours[realm])),
      { bold: true },
    );
  }
}

/// How many realms and people there are now.
function count(at) {
  const { notes, told } = film;
  const people = notes[at].realms.reduce((sum, realm) => sum + realm[1], 0);
  panel(WIDTH - 224, 20, 200, 66);
  write(
    `${notes[at].realms.length} of ${told.score.size} realms`,
    WIDTH - 210,
    40,
    19,
    TEXT,
    { bold: true },
  );
  write(`${people.toLocaleString("en")} people`, WIDTH - 210, 65, 17, DIM);
}

function sentence(text, shown) {
  pen.save();
  pen.globalAlpha = Math.min(1, shown);
  pen.font = "bold 26px Libertine";
  const width = pen.measureText(text).width + 40;
  const middle = Math.max(WIDTH / 2 + 180, 416 + width / 2);
  panel(middle - width / 2, HEIGHT - 72, width, 46);
  write(text, middle, HEIGHT - 48, 26, TEXT, { bold: true, align: "center" });
  pen.restore();
}

function title(u) {
  const { told } = film;
  pen.fillStyle = "rgba(12,10,7,.62)";
  pen.fillRect(0, 0, WIDTH, HEIGHT);
  pen.save();
  pen.globalAlpha = Math.max(0, Math.min(1, u * 6, (1 - u) * 6));
  write(told.title, WIDTH / 2, HEIGHT / 2 - 34, 62, GOLD, {
    align: "center",
    font: "Cinzel",
  });
  write(told.under, WIDTH / 2, HEIGHT / 2 + 34, 25, TEXT, { align: "center" });
  const credit = "Place names by GeoNames · CC BY 4.0";
  write(credit, WIDTH / 2, HEIGHT - 38, 18, TEXT, { align: "center" });
  pen.restore();
}

/// Draws picture `n` of the film; pictures come in order.
export function draw(n) {
  const last = film.notes.length - 1;
  const played = n - TITLE;
  const u = Math.max(0, Math.min(1, played / (PLAY - 1)));
  const at = Math.round(u * last);
  map(at, n / PICTURES);
  if (played < 0) return title(n / TITLE);
  names(at);
  chart(at);
  count(at);
  if (played >= PLAY) return sentence(film.told.close, (played - PLAY) / 8);
  const said = film.lines.findLast((line) => line.from <= at);
  if (!said) return;
  // It fades in, stays seven seconds and leaves the map alone again.
  const seconds = (((at - said.from) / last) * PLAY) / RATE;
  if (seconds < 7)
    sentence(said.text, Math.min(seconds * 3 + 0.1, (7 - seconds) * 2));
}

export async function start() {
  const font = async (name, file, more) =>
    document.fonts.add(
      await new FontFace(name, `url(/web/fonts/${file})`, more).load(),
    );
  await font("Cinzel", "cinzel.ttf");
  await font("Libertine", "LinLibertine_R.otf");
  await font("Libertine", "LinLibertine_RZ.otf", { weight: "bold" });
  const { head, notes } = read(await (await fetch("/notes")).text());
  const told = story({ head, notes });
  const most = Math.max(
    ...[...told.score.values()].map((line) =>
      line.reduce((a, b) => Math.max(a, b), 1),
    ),
  );
  film = {
    head,
    notes,
    told,
    most,
    colours: head.colours,
    picture: land(head.land),
    holdings: new Holdings(head.columns, head.colours),
    // A sentence stays four seconds at least.
    lines: schedule(
      told.lines,
      notes.length,
      Math.ceil(((notes.length - 1) * 4 * RATE) / PLAY),
    ),
  };
  return {
    name: head.name,
    day: head.day,
    // For the site: this film stays when the one of the game itself is not finished.
    under: `${told.under}. This film is drawn from the notes of the game, not filmed in it`,
    pictures: PICTURES,
    still: TITLE + Math.round(PLAY * 0.8),
  };
}
