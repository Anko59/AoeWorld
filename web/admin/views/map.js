// The whole world without fog: who holds which land, where the armies stand
// and where men die. Drawn from summaries; no unit is loaded for it.
import { clamp, h, short, whole } from '../dom.js';
import { COLOURS, groupOf, happened, pactsAt } from '../story.js';

const FULL = Math.PI * 2;
/** How much larger than the whole world the map gets before the live map takes over. */
const CLOSEST = 8;
/** Minutes of the game a conquest stays on the map. */
const RECENT = 30;

/** Names by province number: a label names the province it stands on, whatever the map's side. */
export function provinceNames({ ids, side, labels = [], names }) {
  return match => names ?? Object.fromEntries(labels.map(({ at: { x, y }, name }) => [ids[Math.floor((y / match.side) * side) * side + Math.floor((x / match.side) * side)], name]));
}

function rgb(colour) {
  const ink = h('canvas', { width: 1, height: 1 }).getContext('2d');
  ink.fillStyle = colour;
  ink.fillRect(0, 0, 1, 1);
  return ink.getImageData(0, 0, 1, 1).data;
}

/** Provinces in the colour of their holder, with a darker rim where the holder changes. */
function politicalLayer(ids, side, holders, realms) {
  const canvas = h('canvas', { width: side, height: side });
  const ink = canvas.getContext('2d');
  const picture = ink.createImageData(side, side);
  const colours = realms.map(realm => rgb(realm.colour));
  const holder = i => holders[ids[i]] ?? -1;
  for (let i = 0; i < ids.length; i += 1) {
    const who = holder(i);
    if (who < 0) continue;
    const rim = holder(i + 1) !== who || holder(i - 1) !== who || holder(i + side) !== who || holder(i - side) !== who;
    const [r, g, b] = colours[who];
    const own = realms[who].you;
    picture.data.set(rim ? [r * 0.55, g * 0.55, b * 0.55, own ? 255 : 230] : [r, g, b, own ? 200 : 150], i * 4);
  }
  ink.putImageData(picture, 0, 0);
  return canvas;
}

/** The name of the province at a place, or nothing at sea. */
export function provinceAt(match, { ids, side }, x, y) {
  return match.provinces[ids[Math.floor((y / match.side) * side) * side + Math.floor((x / match.side) * side)]];
}

/** The place itself, or at sea the nearest town: the live map has little to show there. */
export function ashore(match, { ids, side }, x, y) {
  if (side < 2 || ids[Math.floor((y / match.side) * side) * side + Math.floor((x / match.side) * side)]) return [x, y];
  const far = ([a, b]) => Math.hypot(a - x, b - y);
  return match.realms.flatMap(realm => realm.tcs).sort((a, b) => far(a) - far(b))[0] ?? [x, y];
}

export const LENSES = [['land', 'Land'], ['armies', 'Armies'], ['fights', 'Fights'], ['size', 'Size'], ['story', 'Conquest and pacts']];

export function worldMap(match, state, tools) {
  const { ground: { ground, ids, side }, go } = tools;
  const canvas = h('canvas', { class: 'world-map', 'aria-label': 'The whole world, without fog' });
  const tip = h('div', { class: 'tip', hidden: true });
  const box = h('div', { class: 'map' }, canvas, tip);
  const holders = match.holdersAt(state.at);
  const political = politicalLayer(ids, side, holders, match.realms);
  const ink = canvas.getContext('2d');
  let edge = 0;

  /** The part of the world that is shown: its corner, and how much larger than the whole. */
  const look = state.look ??= { x: 0, y: 0, k: 1 };
  const atX = value => (value / match.side - look.x) * look.k * edge;
  const atY = value => (value / match.side - look.y) * look.k * edge;
  const picture = image => ink.drawImage(image, -look.x * look.k * edge, -look.y * look.k * edge, look.k * edge, look.k * edge);
  function disc(x, y, radius, fill, rim = '#1c120899') {
    ink.beginPath();
    ink.arc(x, y, radius, 0, FULL);
    ink.fillStyle = fill;
    ink.fill();
    ink.strokeStyle = rim;
    ink.lineWidth = 1;
    ink.stroke();
  }
  function dot(x, y, radius, fill) {
    ink.beginPath();
    ink.arc(x, y, radius, 0, FULL);
    ink.fillStyle = fill;
    ink.fill();
  }
  function name(realm, x, y, size) {
    ink.font = `700 ${size}px 'Linux Libertine', serif`;
    ink.textAlign = 'center';
    ink.lineWidth = 3.5;
    ink.strokeStyle = '#1a0f06d9';
    ink.strokeText(realm.name, x, y);
    ink.fillStyle = realm.you ? '#ffe9a8' : '#fff6e0';
    ink.fillText(realm.name, x, y);
  }

  const layers = {
    land() {
      picture(political);
      for (const realm of match.realms) for (const [x, y] of realm.tcs) dot(atX(x), atY(y), realm.you ? 2.2 : 1.2, realm.you ? '#ffe08a' : '#fff6e0a6');
      for (const realm of match.best('tiles', state.at, 12)) if (realm.tcs[0]) name(realm, atX(realm.tcs[0][0]), atY(realm.tcs[0][1]) - 9, realm.you ? 19 : 16);
    },
    armies() {
      for (const [player, size, x, y] of [...match.armies].sort((a, b) => b[1] - a[1])) if (size > 9) disc(atX(x), atY(y), 2 + Math.sqrt(size) * 0.7, match.realms[player].colour);
    },
    fights() {
      ink.globalCompositeOperation = 'lighter';
      for (const [x, y, fighters] of match.fights) {
        const radius = 5 + Math.sqrt(fighters) * 1.5;
        const glow = ink.createRadialGradient(atX(x), atY(y), 0, atX(x), atY(y), radius);
        glow.addColorStop(0, '#ffb347e0');
        glow.addColorStop(0.35, '#e8451a99');
        glow.addColorStop(1, '#e8451a00');
        ink.fillStyle = glow;
        ink.fillRect(atX(x) - radius, atY(y) - radius, radius * 2, radius * 2);
      }
      ink.globalCompositeOperation = 'source-over';
    },
    story() {
      const home = id => match.realms[id]?.tcs[0];
      const line = (from, to, colour, width, dash = []) => {
        if (!from || !to) return;
        ink.beginPath();
        ink.setLineDash(dash);
        ink.moveTo(atX(from[0]), atY(from[1]));
        ink.lineTo(atX(to[0]), atY(to[1]));
        ink.strokeStyle = colour;
        ink.lineWidth = width;
        ink.stroke();
        ink.setLineDash([]);
      };
      picture(political);
      for (const pact of pactsAt(match, state.at)) line(home(pact.id), home(pact.with), COLOURS[pact.kind] ?? COLOURS.pact, 2.2, pact.kind === 'truce' ? [6, 4] : []);
      for (const event of happened(match)) {
        const age = (state.at - event.at) * match.minutes;
        if (age < -match.minutes / 2 || age > RECENT || event.x === undefined) continue;
        ink.globalAlpha = 1 - (0.75 * Math.max(0, age)) / RECENT;
        const winner = match.realms[event.by];
        if (winner) line(home(winner.id), [event.x, event.y], winner.colour, 1.5);
        disc(atX(event.x), atY(event.y), groupOf(event) === 'king' ? 9 : 5, winner?.colour ?? COLOURS.land, groupOf(event) === 'king' ? '#ffe08a' : '#fff6e0');
        ink.globalAlpha = 1;
      }
    },
    /** The area of a disc is the land the realm held at that moment. */
    size() {
      for (const realm of [...match.realms].sort((a, b) => match.of('tiles', b, state.at) - match.of('tiles', a, state.at))) {
        const [home] = realm.tcs;
        const tiles = match.of('tiles', realm, state.at);
        if (home && tiles) disc(atX(home[0]), atY(home[1]), Math.sqrt(tiles) / 9, realm.colour);
      }
      for (const realm of match.best('tiles', state.at, 10)) if (realm.tcs[0]) name(realm, atX(realm.tcs[0][0]), atY(realm.tcs[0][1]) + 5, 16);
    },
  };

  function paint() {
    const ratio = Math.min(2, (devicePixelRatio || 1) * tools.zoom());
    edge = Math.min(box.clientWidth, box.clientHeight);
    if (!edge) return;
    canvas.width = canvas.height = Math.round(edge * ratio);
    canvas.style.width = canvas.style.height = `${edge}px`;
    ink.setTransform(ratio, 0, 0, ratio, 0, 0);
    ink.fillStyle = '#26394a';
    ink.fillRect(0, 0, edge, edge);
    picture(ground);
    if (['fights', 'armies', 'story'].includes(state.lens)) {
      ink.fillStyle = '#120b0499';
      ink.fillRect(0, 0, edge, edge);
    }
    layers[state.lens]();
  }

  /** The pointer's place on the screen's square and in the world, whatever the page's zoom. */
  function where(event) {
    const { left, top, width, height } = canvas.getBoundingClientRect();
    const [px, py] = [clamp((event.clientX - left) / width, 0, 0.9999), clamp((event.clientY - top) / height, 0, 0.9999)];
    return { px, py, x: (look.x + px / look.k) * match.side, y: (look.y + py / look.k) * match.side };
  }
  const idAt = ({ x, y }) => ids[Math.floor((y / match.side) * side) * side + Math.floor((x / match.side) * side)];
  /** What lies under the pointer: an army or a fight where they are drawn, else a town, else the land. */
  function thingAt(point) {
    const near = (list, reach) => list.map(one => ({ ...one, far: Math.hypot(atX(one.x) - point.px * edge, atY(one.y) - point.py * edge) })).filter(one => one.far < reach).sort((a, b) => a.far - b.far)[0];
    const armies = state.lens === 'armies' && near(match.armies.map(([id, size, x, y]) => ({ id, size, x, y, kind: 'army' })), 14);
    const fights = state.lens === 'fights' && near(match.fights.map(([x, y, size, players]) => ({ id: +Object.keys(players).sort((a, b) => players[b] - players[a])[0], size, x, y, kind: 'fight' })), 20);
    const land = holders[idAt(point)];
    return armies || fights || near(match.realms.flatMap(realm => realm.tcs.map(([x, y]) => ({ id: realm.id, x, y, kind: 'town' }))), 9)
      || (land === undefined ? undefined : { id: land, kind: 'land', x: point.x, y: point.y });
  }
  function move(k, x, y) {
    look.k = clamp(k, 1, CLOSEST);
    look.x = clamp(x, 0, 1 - 1 / look.k);
    look.y = clamp(y, 0, 1 - 1 / look.k);
    // The place last looked at: "Map without fog" begins there.
    state.seen = look.k > 1 ? [(look.x + 0.5 / look.k) * match.side, (look.y + 0.5 / look.k) * match.side] : null;
    paint();
  }
  canvas.addEventListener('wheel', event => {
    event.preventDefault();
    const { px, py, x, y } = where(event), k = look.k * (event.deltaY < 0 ? 1.25 : 0.8);
    if (k > CLOSEST * 1.2) {
      const thing = thingAt(where(event));
      go(...(thing?.kind === 'army' || thing?.kind === 'fight' ? [x, y] : ashore(match, tools.ground, x, y)).map(Math.round));
    }
    else { const next = clamp(k, 1, CLOSEST); move(next, x / match.side - px / next, y / match.side - py / next); }
  }, { passive: false });
  let held = null, dragged = false;
  canvas.addEventListener('pointerdown', event => { held = where(event); dragged = false; });
  canvas.addEventListener('pointerup', () => { held = null; });
  canvas.addEventListener('pointermove', event => {
    const point = where(event), id = idAt(point), realm = match.realms[holders[id]];
    if (held && event.buttons && look.k > 1) {
      dragged ||= Math.hypot(point.px - held.px, point.py - held.py) > 0.006;
      if (dragged) move(look.k, held.x / match.side - point.px / look.k, held.y / match.side - point.py / look.k);
    }
    tip.hidden = !id;
    if (!id) return;
    tip.replaceChildren(h('b', {}, match.provinces[id] || 'Unnamed land'), h('br'), realm ? `${realm.name}, ${whole(match.of('pop', realm, state.at))} people, army worth ${short(match.of('value', realm, state.at))}` : 'held by nobody');
    tip.style.transform = `translate(${Math.min(point.px * edge + 14, edge - 230)}px, ${Math.min(point.py * edge + 14, edge - 50)}px)`;
  });
  canvas.addEventListener('pointerleave', () => { tip.hidden = true; });
  canvas.addEventListener('click', event => {
    const picked = !dragged && thingAt(where(event));
    if (picked) tools.set({ picked, seen: [picked.x, picked.y] });
  });
  new ResizeObserver(paint).observe(box);
  return { box, paint };
}
