import { kindSprite } from '/interface/ui-art.js';
import { buildingKind } from '/interface/menu/catalog.js';
import { buildingSprite, onSprites } from '/navigation/landscape/sprites.js';

// The ground plan of a war camp, seen as on the map: x runs to the lower right,
// y to the lower left. It only draws and says which tile is meant; every rule
// is Rust's. `kinds` gives each building's size and picture.
const LEAST = 11, MOST = 1.1, BORDER = 3;

export function campPlan(canvas, act) {
  const context = canvas.getContext('2d');
  let sites = [], kinds = null, colour = 0, tool = null, chosen = null;
  let zoom = .3, middle = [0, 0], own = false, extent = null, drag = null, pointer = null, frame = 0;
  const watched = onSprites(() => { if (canvas.isConnected && canvas.offsetParent) redraw(); });

  const place = (x, y) => [
    canvas.width / 2 + ((x - y) - (middle[0] - middle[1])) * 64 * zoom,
    canvas.height / 2 + ((x + y) - (middle[0] + middle[1])) * 32 * zoom];
  const under = event => {
    const box = canvas.getBoundingClientRect(), scale = canvas.width / box.width;
    const across = ((event.clientX - box.left) * scale - canvas.width / 2) / (64 * zoom) + middle[0] - middle[1];
    const down = ((event.clientY - box.top) * scale - canvas.height / 2) / (32 * zoom) + middle[0] + middle[1];
    return [(across + down) / 2, (down - across) / 2];
  };
  const tile = event => under(event).map(Math.floor);
  const rect = (code, x, y, turned) => {
    const { side, depth } = kinds[code];
    return turned ? [x, y, x + depth, y + side] : [x, y, x + side, y + depth];
  };
  // A building hangs under the pointer by its middle, as on the map.
  const corner = (code, at) => [at[0] - Math.floor((kinds[code].side - 1) / 2), at[1] - Math.floor((kinds[code].depth - 1) / 2)];
  const rows = () => Array.from({ length: sites.length / 4 }, (_, at) => sites.slice(at * 4, at * 4 + 4));
  const standing = ([x, y]) => rows().find(([code, ...at]) => {
    const [x0, y0, x1, y1] = rect(code, ...at);
    return x >= x0 && x < x1 && y >= y0 && y < y1;
  });
  // How far the camp reaches on the screen, in half tiles: left, top, right, bottom.
  function reaches() {
    const all = rows().map(row => rect(...row)).map(([x0, y0, x1, y1]) => [x0 - y1, x0 + y0, x1 - y0, x1 + y1]);
    return all.length ? all.reduce((a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])])
      : [-LEAST, -LEAST, LEAST, LEAST];
  }
  // Which sides of the camp lie outside the picture.
  function cut([left, top, right, bottom]) {
    const across = canvas.width / (128 * zoom), down = canvas.height / (64 * zoom), u = middle[0] - middle[1], v = middle[0] + middle[1];
    return [left < u - across, top < v - down, right > u + across, bottom > v + down];
  }
  // The plan shows the whole camp with room around it, until the player zooms.
  function fit() {
    const [left, top, right, bottom] = reaches(), u = (left + right) / 2, v = (top + bottom) / 2;
    middle = [(u + v) / 2, (v - u) / 2];
    zoom = Math.min(MOST, canvas.width / (Math.max(right - left + 2 * BORDER, LEAST) * 64),
      canvas.height / (Math.max(bottom - top + 2 * BORDER, LEAST) * 32));
  }
  function outline(area, fill, stroke) {
    const [x0, y0, x1, y1] = area;
    context.beginPath();
    for (const corner of [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]) context.lineTo(...place(...corner));
    context.closePath();
    if (fill) { context.fillStyle = fill; context.fill(); }
    if (stroke) { context.strokeStyle = stroke; context.stroke(); }
  }
  function building([code, x, y, turned], ghost) {
    const kind = kinds[code], area = rect(code, x, y, turned);
    const wall = kind.side === 1 && kind.depth === 1;
    outline(area, ghost ? '#ffffff55' : kind.open ? '#0000002e' : '#8c1f1066', ghost ? '#fff6b0' : kind.open ? '#00000040' : '#ff7a5c');
    const [px, py] = place((area[0] + area[2]) / 2, (area[1] + area[3]) / 2);
    const sprite = buildingSprite(turned ? kind.turned : kind.picture, colour);
    context.globalAlpha = ghost || !kind.open ? .65 : 1;
    if (sprite) {
      const scale = sprite.native * zoom / sprite.width;
      context.drawImage(sprite.canvas, px - sprite.ox * scale, py - sprite.oy * scale, sprite.width * scale, sprite.height * scale);
    } else if (wall) outline(area, '#8f8f88');
    else {
      const icon = kindSprite(buildingKind(code), 96), size = Math.min(area[2] - area[0], area[3] - area[1]) * 58 * zoom;
      if (icon) context.drawImage(icon, px - size / 2, py - size * .7, size, size);
    }
    context.globalAlpha = 1;
    if (chosen && chosen[1] === x && chosen[2] === y) { context.lineWidth = 3; outline(area, '', '#fff6b0'); context.lineWidth = 1; }
  }
  function draw() {
    frame = 0;
    if (!kinds) return;
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.fillStyle = '#5f7f3c'; context.fillRect(0, 0, canvas.width, canvas.height);
    context.lineWidth = 1;
    // Tile lines, only those in view; every fourth is stronger, and alone far out.
    const reach = Math.ceil(canvas.width / (64 * zoom) / 2 + canvas.height / (32 * zoom) / 2) + 1;
    const [cx, cy] = middle.map(Math.round), step = zoom < .12 ? 4 : 1;
    for (let at = -reach; at <= reach; at++) {
      for (const [line, from, to] of [[cx + at, [cx + at, cy - reach], [cx + at, cy + reach]], [cy + at, [cx - reach, cy + at], [cx + reach, cy + at]]]) {
        if (line % step) continue;
        context.strokeStyle = line % 4 ? '#ffffff18' : '#ffffff38';
        context.beginPath(); context.moveTo(...place(...from)); context.lineTo(...place(...to)); context.stroke();
      }
    }
    const moved = drag?.site;
    rows().filter(row => !moved || row.some((value, at) => value !== moved[at]))
      .sort((a, b) => a[1] + a[2] - b[1] - b[2]).forEach(row => building(row));
    if (moved) building([moved[0], moved[1] + drag.by[0], moved[2] + drag.by[1], moved[3]], true);
    else if (drag?.line) {
      const [a, b] = drag.line, length = Math.max(Math.abs(b[0] - a[0]), Math.abs(b[1] - a[1]), 1);
      for (let at = 0; at <= length; at++) building([tool, Math.round(a[0] + (b[0] - a[0]) * at / length), Math.round(a[1] + (b[1] - a[1]) * at / length), 0], true);
    } else if (tool !== null && pointer) building([tool, ...corner(tool, pointer), 0], true);
  }
  function redraw() { frame ||= requestAnimationFrame(draw); }
  function size() {
    const ratio = devicePixelRatio || 1, width = Math.round(canvas.clientWidth * ratio), height = Math.round(canvas.clientHeight * ratio);
    if (!width || (canvas.width === width && canvas.height === height)) return;
    canvas.width = width; canvas.height = height;
    if (!own) fit();
    redraw();
  }
  new ResizeObserver(size).observe(canvas);

  canvas.addEventListener('pointerdown', event => {
    if (!kinds || event.button === 2) return;
    canvas.setPointerCapture(event.pointerId);
    const at = tile(event), site = tool === null && event.button === 0 ? standing(at) : null;
    if (tool !== null && event.button === 0) drag = kinds[tool].line ? { line: [at, at] } : { put: true };
    else if (site) { chosen = site; act.choose(site); drag = { site, from: at, by: [0, 0] }; }
    else { chosen = null; act.choose(null); drag = { ground: under(event) }; }
    redraw();
  });
  canvas.addEventListener('pointermove', event => {
    pointer = tile(event);
    if (drag?.line) drag.line[1] = pointer;
    else if (drag?.site) drag.by = [pointer[0] - drag.from[0], pointer[1] - drag.from[1]];
    else if (drag?.ground) {
      const now = under(event);
      middle = [middle[0] + drag.ground[0] - now[0], middle[1] + drag.ground[1] - now[1]];
      own = true;
    }
    redraw();
  });
  canvas.addEventListener('pointerup', event => {
    const done = drag; drag = null;
    if (done?.line) act.step(1, [tool, ...done.line[0], ...done.line[1]]);
    else if (done?.put) act.step(0, [tool, ...corner(tool, tile(event))]);
    else if (done?.site && (done.by[0] || done.by[1])) {
      if (act.step(3, [...done.from, ...done.by])) chosen = [done.site[0], done.site[1] + done.by[0], done.site[2] + done.by[1], done.site[3]];
    }
    redraw();
  });
  canvas.addEventListener('pointercancel', () => { drag = null; redraw(); });
  canvas.addEventListener('pointerleave', () => { if (!drag) { pointer = null; redraw(); } });
  canvas.addEventListener('contextmenu', event => { event.preventDefault(); act.step(2, tile(event)); });
  canvas.addEventListener('wheel', event => {
    event.preventDefault();
    const before = under(event);
    zoom = Math.min(MOST, Math.max(.02, zoom * Math.exp(-event.deltaY / 600)));
    const after = under(event);
    middle = [middle[0] + before[0] - after[0], middle[1] + before[1] - after[1]];
    own = true; redraw();
  }, { passive: false });

  return {
    kinds(rows, tint) { kinds = rows; colour = tint; redraw(); },
    // The plan grows with the camp. One the player moved or zoomed stays as it
    // is until the camp grows past its edge.
    show(next, whole = false) {
      sites = next;
      if (whole) { own = false; chosen = null; }
      if (chosen && !standing(chosen.slice(1, 3))) chosen = null;
      if (!kinds) return;
      const before = extent, out = cut(extent = reaches());
      const grown = side => !before || (side < 2 ? extent[side] < before[side] : extent[side] > before[side]);
      if (canvas.width && (whole || out.some((beyond, side) => beyond && (!own || grown(side))))) { own = false; fit(); }
      redraw();
    },
    tool(code) { tool = code; chosen = null; redraw(); },
    chosen: () => chosen && (standing(chosen.slice(1, 3)) ?? null),
    close: watched,
  };
}
