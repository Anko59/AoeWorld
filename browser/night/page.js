/* global document, fetch, atob, OffscreenCanvas, ImageData, FontFace */
// Draws one picture of the film after the other: the water and heights of the land as the game's own
// small map shows it, who holds what, where soldiers stand and fight, a chart
// and the five realms the story is about. Nothing here is original game art.
import {
  MINIMAP_CLASSES,
  MINIMAP_HEADER_BYTES,
  decodeMinimap,
} from "/web/minimap.js";
import { clash, crowd, field, groups } from "./battle.js";
import { apart, near } from "./sides.js";
import {
  DIM,
  GOLD,
  HEIGHT,
  TEXT,
  WIDTH,
  css,
  film,
  label,
  light,
  panel,
  pen,
  write,
} from "./brush.js";
import {
  APART,
  CLOSE,
  RATE,
  TITLE,
  pictures,
  sentences,
  view,
} from "./camera.js";
import { close, stops } from "./stops.js";
import { clock, read, story } from "./story.js";

const OPENING = TITLE * RATE;
/// A sentence of the whole map stays this many seconds.
const READ = 4;
/// A battle fills the frame with about this many tiles; a square has 16.
const TILES = 88;
const SQUARE = 16;
/// The middle of the frame that chart and count leave free.
const FREE = [WIDTH / 2 + 110, HEIGHT / 2 - 10];
/// The map as a diamond, as in the game: its middle, half its width and height.
const MIDDLE = [WIDTH / 2 + 20, HEIGHT / 2];
const HALF = [612, 344];

/// Where a place of the map lies on the picture of the whole map.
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
    /// The houses near each watched battle: a note names them only when they changed.
    this.houses = new Map();
    this.picture = new OffscreenCanvas(columns, columns);
  }
  to(notes, at) {
    if (this.next > at + 1) throw new Error("the film goes forward only");
    if (this.next === at + 1) return;
    for (; this.next <= at; this.next++) {
      const note = notes[this.next];
      if (note.whole) this.owner.fill(-1);
      for (const [cell, owner] of note.land) this.owner[cell] = owner;
      for (const { square, houses } of note.near ?? [])
        if (houses) this.houses.set(square, houses);
    }
    const image = new ImageData(this.columns, this.columns);
    for (const [cell, owner] of this.owner.entries())
      if (owner >= 0) image.data.set([...this.colours[owner], 235], cell * 4);
    this.picture.getContext("2d").putImageData(image, 0, 0);
  }
}

/// The map as the camera `eye` sees it; from `down` on, armies are crowds.
function map(at, part, eye, down, n, stop) {
  const { notes, head, holdings, picture, colours } = film;
  const note = notes[at];
  const middle = (cell) => [
    (cell % head.columns) + 0.5,
    Math.floor(cell / head.columns) + 0.5,
  ];
  const on = (x, y) => {
    const [left, top] = place(x, y, head.columns);
    return [
      eye.to[0] + (left - eye.x) * eye.zoom,
      eye.to[1] + (top - eye.y) * eye.zoom,
    ];
  };
  const inside = ([x, y]) =>
    x > -90 && y > -90 && x < WIDTH + 90 && y < HEIGHT + 90;
  pen.fillStyle = "#15120d";
  pen.fillRect(0, 0, WIDTH, HEIGHT);
  pen.imageSmoothingEnabled = true;
  holdings.to(notes, at);
  const seen = (draw) => {
    pen.save();
    pen.translate(...eye.to);
    pen.scale(eye.zoom, eye.zoom);
    pen.translate(-eye.x, -eye.y);
    draw();
    pen.restore();
  };
  seen(() => lay(picture));
  // Towns grow and break off square by square: a little blur makes ground of them.
  pen.save();
  pen.filter = `blur(${2.5 * eye.zoom ** 0.8}px)`;
  seen(() => lay(holdings.picture, 0.8 - 0.35 * down));
  pen.restore();
  const crowds = Math.max(0, Math.min(1, down * 2.5 - 0.9));
  const fights = note.fights.filter(([, men]) => men >= 6);
  if (crowds < 1) {
    pen.save();
    pen.globalAlpha = 1 - crowds;
    const large = eye.zoom ** 0.5;
    for (const [cell, owner, men] of note.men) {
      const [x, y] = on(...middle(cell));
      pen.beginPath();
      pen.arc(x, y, Math.min(7, 0.9 + Math.sqrt(men) * 0.42) * large, 0, 7);
      pen.fillStyle = css(light(colours[owner]));
      pen.fill();
      pen.lineWidth = 0.8;
      pen.strokeStyle = "rgba(0,0,0,.7)";
      pen.stroke();
    }
    for (const [cell, men] of fights) {
      const [x, y] = on(...middle(cell));
      pen.beginPath();
      pen.arc(x, y, Math.min(22, 5 + Math.sqrt(men) * 1.1) * large, 0, 7);
      pen.lineWidth = 2;
      pen.strokeStyle = `rgba(255,${120 + 60 * Math.sin(n * 0.5)},40,.85)`;
      pen.stroke();
    }
    pen.restore();
  }
  if (crowds > 0) {
    pen.save();
    pen.globalAlpha = crowds;
    const { columns } = head;
    if (stop?.battle)
      stop.colours ??= apart(Math.min(stop.at, notes.length - 1), stop);
    const from = {
      on,
      columns,
      colours: stop?.colours ?? colours,
      zoom: Math.min(9, eye.zoom),
      n,
    };
    // Where the game noted every man, he is drawn; elsewhere a crowd stands for the men.
    const now = stop && close(note, stop.cell, columns);
    const known = (cell) => {
      if (!now) return false;
      const [x, y] = middle(cell);
      const [a, b] = middle(now.square);
      return (Math.abs(x - a) + Math.abs(y - b)) * SQUARE <= 40;
    };
    for (const group of groups(notes, at, part))
      if (!known(group.cell) && inside(on(...middle(group.cell))))
        crowd(group, from);
    for (const [cell, men] of fights)
      if (!known(cell) && inside(on(...middle(cell)))) clash(cell, men, from);
    if (now)
      field(
        now,
        close(notes[at + 1], stop.cell, columns),
        holdings.houses.get(now.square) ?? [],
        part,
        {
          ...from,
          tile: (x, y) => on(x / SQUARE, y / SQUARE),
          size: eye.zoom * (HALF[0] / columns / SQUARE),
        },
      );
    pen.restore();
  }
  return on;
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
    label(told.name(realm), left, top, 19, css(light(colours[realm])));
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
  pen.restore();
}

/// Draws picture `n` of the film; pictures come in order.
export function draw(n) {
  const { notes, play, lines, told } = film;
  const played = n - OPENING;
  const picture = play[Math.max(0, Math.min(play.length - 1, played))];
  const whole = played < 0 || played >= play.length;
  const at = Math.floor(whole ? Math.round(picture.at) : picture.at);
  const eye = view(whole ? { near: 0 } : picture, MIDDLE, picture.stop?.target);
  const down = whole ? 0 : picture.near;
  const on = map(at, picture.at - at, eye, down, n, picture.stop);
  if (played < 0) return title(n / OPENING);
  if (down < 0.4) {
    pen.save();
    pen.globalAlpha = 1 - down * 2.5;
    names(at);
    pen.restore();
  }
  if (down > 0.6 && picture.stop) near(at, picture.stop, on, down * 2.5 - 1.5);
  chart(Math.min(at, notes.length - 1));
  count(at);
  if (played >= play.length)
    return sentence(told.close, (played - play.length) / 8);
  if (picture.said)
    return sentence(
      picture.stop.text,
      Math.min(picture.said * 3, picture.left * 3),
    );
  const said = lines.findLast((line) => line.from <= played);
  if (said && played < said.to)
    sentence(
      said.text,
      Math.min((played - said.from) / 8 + 0.1, (said.to - played) / 8),
    );
}

/// The stops with the part of the picture the camera goes to.
function targets(all, columns) {
  return all.map((stop) => {
    const [x, y] = place(
      (stop.cell % columns) + 0.5,
      Math.floor(stop.cell / columns) + 0.5,
      columns,
    );
    // A realm without a battle is shown with its ground round it.
    const zoom = stop.battle
      ? (columns * SQUARE) / TILES
      : Math.max(3, Math.min(9, 70 / (stop.reach + 5)));
    return { ...stop, target: { x, y, zoom, free: FREE } };
  });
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
  const last = notes.length - 1;
  const goes = targets(stops({ head, notes }, told, APART), head.columns);
  // Who the camera goes to belongs into the chart.
  for (const { realm } of goes)
    if (realm !== undefined && !told.cast.includes(realm))
      told.cast.push(realm);
  const play = pictures(goes, last);
  const largest = goes.find((stop) => stop.largest);
  // What a stop tells is not told twice.
  const lines = told.lines.filter(
    (line) =>
      !(line.fight !== undefined && largest) &&
      !goes.some((stop) => stop.text === line.text),
  );
  Object.assign(film, {
    head,
    notes,
    told,
    most,
    play,
    colours: head.colours,
    picture: land(head.land),
    holdings: new Holdings(head.columns, head.colours),
    lines: sentences(lines, play, READ),
  });
  const still = largest
    ? play.findIndex((picture) => picture.stop === largest && picture.said > 2)
    : Math.round(play.length * 0.8);
  return {
    name: head.name,
    day: head.day,
    under: told.under,
    pictures: OPENING + play.length + CLOSE * RATE,
    still: OPENING + still,
  };
}
