// Native building ids come from each observed building's age, including fog
// memories. Bake requested DAT compositions once; never decode on a draw frame.
// Beyond LIMIT pictures, one that no view asked for in KEEP_MS makes room. What
// is in view always stays: 199 realms' colours can need more than LIMIT.
const BAKE = 160, LIMIT = 256, KEEP_MS = 5000;
// Pictures that finish close together are shown together, in one redraw.
const SHOW_MS = 200;
const watchers = new Set(), wake = () => { for (const watcher of watchers) watcher(); };
let assets = null, queue = Promise.resolve(), shown = 0, late = 0;
// Draws again now, or once the last redraw is SHOW_MS ago: never not at all.
function show() {
  clearTimeout(late); late = 0;
  shown = performance.now(); wake();
}
export const spriteReady = () => assets !== null;
export function onSprites(callback) { watchers.add(callback); return () => watchers.delete(callback); }
export function installSprites(recipes) {
  assets = { recipes, baked: new Map(), pending: new Set(), chunks: new Map(), pages: new Map() };
  wake();
}
// A dropped canvas keeps its pixels until the browser collects it, which can
// take minutes. Without a size it holds none.
function release(canvas) { canvas.width = canvas.height = 0; }
// Pictures are kept in the order they were last asked for.
function keep(baked, key, sprite) {
  const now = performance.now();
  baked.delete(key);
  while (baked.size >= LIMIT) {
    const [oldest, { sprite: old, used }] = baked.entries().next().value;
    if (now - used < KEEP_MS) break;
    baked.delete(oldest);
    if (old) release(old.canvas);
  }
  baked.set(key, { sprite, used: now });
}
async function image(path) {
  const value = new Image(); value.src = path; await value.decode(); return value;
}
async function spritePixels(assets, frame, colour) {
  const { chunks, pages } = assets;
  if (frame.bytes) {
    const [file, offset, length] = frame.bytes;
    let chunk = chunks.get(file);
    if (!chunk) {
      if (!/^(?:buildings\/(?:actors\/)?|civilisations\/)?[a-zA-Z0-9_-]+\.bin$/.test(file)) throw Error('Invalid native thumbnail chunk');
      const response = await fetch(`/asset-pack/${file}`);
      if (!response.ok) throw Error('Missing native thumbnail chunk');
      chunk = new Uint8Array(await response.arrayBuffer());
      // Two encoded chunks only; decoded pixels are released after composition.
      if (chunks.size === 2) chunks.delete(chunks.keys().next().value);
      chunks.set(file, chunk);
    }
    const wasm = await (assets.wasm ??= import('/pkg/aoe_client.js'));
    const rgba = wasm.strategic_frame(chunk.subarray(offset, offset + length), frame.width, frame.height, colour);
    return new ImageData(new Uint8ClampedArray(rgba), frame.width, frame.height);
  }
  const key = frame.images[0];
  let pair = pages.get(key);
  if (!pair) {
    const valid = file => typeof file === 'string' && /^(?:buildings\/(?:actors\/)?)?[a-zA-Z0-9_-]+\.png$/.test(file);
    if (!frame.images.every(valid)) throw Error('Invalid thumbnail page');
    pair = await Promise.all(frame.images.map(file => image(`/asset-pack/${file}`)));
    if (pages.size === 2) pages.delete(pages.keys().next().value);
    pages.set(key, pair);
  }
  const cut = source => {
    const c = document.createElement('canvas'); c.width = frame.width; c.height = frame.height;
    const ctx = c.getContext('2d', { willReadFrequently: true });
    ctx.drawImage(source, frame.x, frame.y, frame.width, frame.height, 0, 0, frame.width, frame.height);
    const pixels = ctx.getImageData(0, 0, frame.width, frame.height);
    release(c);
    return pixels;
  };
  const output = cut(pair[0]), mask = cut(pair[1]).data, d = output.data;
  const team = [(colour >> 16) & 255, (colour >> 8) & 255, colour & 255];
  for (let i = 0; i < d.length; i += 4) {
    const weight = mask[i + 3], shade = .65 + Math.min(mask[i], 7) / 7 * .35;
    for (let ch = 0; ch < 3; ch++) d[i + ch] = Math.round((team[ch] * shade * weight + d[i + ch] * (255 - weight)) / 255);
    d[i + 3] = Math.round((255 * weight + d[i + 3] * (255 - weight)) / 255);
  }
  return output;
}
async function bake(assets, id, colour, key) {
  const { recipes, baked } = assets;
  const parts = recipes.get(id);
  const left = Math.min(...parts.map(p => p.dx - p.frame.anchor_x));
  const top = Math.min(...parts.map(p => p.dy - p.frame.anchor_y));
  const right = Math.max(...parts.map(p => p.dx + p.frame.width - p.frame.anchor_x));
  const bottom = Math.max(...parts.map(p => p.dy + p.frame.height - p.frame.anchor_y));
  const width = right - left, height = bottom - top, scale = Math.min(1, BAKE / Math.max(width, height));
  const canvas = document.createElement('canvas'); canvas.width = Math.ceil(width * scale); canvas.height = Math.ceil(height * scale);
  const context = canvas.getContext('2d');
  for (const p of parts) {
    const f = p.frame, source = document.createElement('canvas'); source.width = f.width; source.height = f.height;
    source.getContext('2d').putImageData(await spritePixels(assets, f, colour), 0, 0);
    context.drawImage(source, (p.dx - f.anchor_x - left) * scale, (p.dy - f.anchor_y - top) * scale, f.width * scale, f.height * scale);
    release(source);
  }
  // Tint before composing, so upper unmasked parts cover lower player masks.
  keep(baked, key, { canvas, width: canvas.width, height: canvas.height, ox: -left * scale, oy: -top * scale, native: width / (parts[0].scale ?? 1) });
}
export function buildingSprite(id, colour) {
  const pack = assets;
  if (!pack) return null;
  const { baked, pending, recipes } = pack;
  const key = `${id}:${colour & 0xffffff}`;
  const known = baked.get(key);
  if (known) {
    baked.delete(key); baked.set(key, known);
    known.used = performance.now();
    return known.sprite;
  }
  if (recipes.has(id) && !pending.has(key) && pending.size < LIMIT) {
    pending.add(key);
    // Yield between compositions so cached native decodes cannot monopolize input.
    queue = queue.then(async () => {
      await new Promise(resolve => setTimeout(resolve, 0));
      if (pack === assets) await bake(pack, id, colour, key);
    }).catch(() => {
      // A missing source keeps its generic symbol without a request/redraw loop.
      keep(baked, key, null);
    }).finally(() => {
      pending.delete(key);
      if (pack !== assets) return;
      const wait = shown + SHOW_MS - performance.now();
      if (!pending.size || wait <= 0) show();
      else late ||= setTimeout(show, wait);
    });
  }
  return null;
}
