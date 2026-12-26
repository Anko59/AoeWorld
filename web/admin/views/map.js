// The whole world without fog: who holds which land, where the armies stand
// and where men die. Drawn from summaries; no unit is loaded for it.
import { clamp, h, short, whole } from '../dom.js';

const FULL = Math.PI * 2;

/** The province numbers of the map picture, one for each of its points. */
export function readProvinces(image) {
  const canvas = h('canvas', { width: image.width, height: image.height });
  const ink = canvas.getContext('2d', { willReadFrequently: true });
  ink.drawImage(image, 0, 0);
  const { data } = ink.getImageData(0, 0, image.width, image.height);
  return Uint16Array.from({ length: image.width * image.height }, (_, i) => data[i * 4] | (data[i * 4 + 1] << 8));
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
export function provinceAt(match, x, y) {
  const { ids, side } = match.ground;
  return match.provinces[ids[Math.floor((y / match.side) * side) * side + Math.floor((x / match.side) * side)]];
}

export const LENSES = [['land', 'Land'], ['armies', 'Armies'], ['fights', 'Fights'], ['size', 'Size through time']];

export function worldMap(match, state, tools) {
  const { pictures, go } = tools;
  const canvas = h('canvas', { class: 'world-map', 'aria-label': 'The whole world, without fog' });
  const tip = h('div', { class: 'tip', hidden: true });
  const box = h('div', { class: 'map' }, canvas, tip);
  const { ids, side } = match.ground;
  const political = politicalLayer(ids, side, match.holders, match.realms);
  const ink = canvas.getContext('2d');
  let edge = 0;

  const at = value => (value / match.side) * edge;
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
      ink.drawImage(political, 0, 0, edge, edge);
      for (const realm of match.realms) for (const [x, y] of realm.tcs) dot(at(x), at(y), realm.you ? 2.2 : 1.2, realm.you ? '#ffe08a' : '#fff6e0a6');
      for (const realm of match.best('tiles', match.last, 12)) if (realm.tcs[0]) name(realm, at(realm.tcs[0][0]), at(realm.tcs[0][1]) - 9, realm.you ? 19 : 16);
    },
    armies() {
      for (const [player, size, x, y] of [...match.armies].sort((a, b) => b[1] - a[1])) if (size > 9) disc(at(x), at(y), 2 + Math.sqrt(size) * 0.7, match.realms[player].colour);
    },
    fights() {
      ink.globalCompositeOperation = 'lighter';
      for (const [x, y, fighters] of match.fights) {
        const radius = 5 + Math.sqrt(fighters) * 1.5;
        const glow = ink.createRadialGradient(at(x), at(y), 0, at(x), at(y), radius);
        glow.addColorStop(0, '#ffb347e0');
        glow.addColorStop(0.35, '#e8451a99');
        glow.addColorStop(1, '#e8451a00');
        ink.fillStyle = glow;
        ink.fillRect(at(x) - radius, at(y) - radius, radius * 2, radius * 2);
      }
      ink.globalCompositeOperation = 'source-over';
    },
    /** The area of a disc is the land the realm held at that moment. */
    size() {
      for (const realm of [...match.realms].sort((a, b) => match.of('tiles', b, state.at) - match.of('tiles', a, state.at))) {
        const [home] = realm.tcs;
        const tiles = match.of('tiles', realm, state.at);
        if (home && tiles) disc(at(home[0]), at(home[1]), Math.sqrt(tiles) / 9, realm.colour);
      }
      for (const realm of match.best('tiles', state.at, 10)) if (realm.tcs[0]) name(realm, at(realm.tcs[0][0]), at(realm.tcs[0][1]) + 5, 16);
    },
  };

  function paint() {
    const ratio = Math.min(2, (devicePixelRatio || 1) * tools.zoom());
    edge = Math.min(box.clientWidth, box.clientHeight);
    if (!edge) return;
    canvas.width = canvas.height = Math.round(edge * ratio);
    canvas.style.width = canvas.style.height = `${edge}px`;
    ink.setTransform(ratio, 0, 0, ratio, 0, 0);
    ink.drawImage(pictures.ground, 0, 0, edge, edge);
    if (state.lens === 'fights' || state.lens === 'armies') {
      ink.fillStyle = '#120b0499';
      ink.fillRect(0, 0, edge, edge);
    }
    layers[state.lens]();
  }

  /** The pointer's place as parts of the map, whatever the page's zoom. */
  function where(event) {
    const { left, top, width, height } = canvas.getBoundingClientRect();
    return [clamp((event.clientX - left) / width, 0, 0.9999), clamp((event.clientY - top) / height, 0, 0.9999)];
  }
  canvas.addEventListener('pointermove', event => {
    const [px, py] = where(event).map(part => part * edge);
    const id = ids[Math.floor((py / edge) * side) * side + Math.floor((px / edge) * side)];
    const realm = match.realms[match.holders[id]];
    tip.hidden = !id;
    if (!id) return;
    tip.replaceChildren(h('b', {}, match.provinces[id] || 'Unnamed land'), h('br'), realm ? `${realm.name}, ${whole(match.of('pop', realm, match.last))} people, army worth ${short(match.of('value', realm, match.last))}` : 'held by nobody');
    tip.style.transform = `translate(${Math.min(px + 14, edge - 230)}px, ${Math.min(py + 14, edge - 50)}px)`;
  });
  canvas.addEventListener('pointerleave', () => { tip.hidden = true; });
  canvas.addEventListener('click', event => {
    const [x, y] = where(event);
    go(Math.round(x * match.side), Math.round(y * match.side));
  });
  new ResizeObserver(paint).observe(box);
  return { box, paint };
}
