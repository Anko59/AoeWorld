// Symbols of the board kept as pictures. A pan moves hundreds of symbols that
// look the same as in the frame before: portraits, rims, plates and their text
// are painted once, and only the picture is placed again.
const PAD = 16, KEEP = 600;

export function createStamps() {
  const stamps = new Map(), arts = new WeakMap();
  let look = '', turn = 0, named = 0;
  const release = (key, stamp) => { stamps.delete(key); if (stamp.canvas) stamp.canvas.width = 0; };
  const clear = () => { for (const [key, stamp] of stamps) release(key, stamp); };
  return {
    // A short name for a picture, 0 while it is missing.
    art(picture) {
      if (!picture) return 0;
      if (!arts.has(picture)) arts.set(picture, ++named);
      return arts.get(picture);
    },
    // Called once per frame, before the symbols. The pictures depend on the
    // size of a CSS px and on how the context scales images.
    begin(context) {
      const next = `${context.getTransform().a},${context.imageSmoothingEnabled}`;
      if (next !== look) { look = next; clear(); }
      if (stamps.size > KEEP) for (const [key, stamp] of stamps) if (stamp.turn < turn) release(key, stamp);
      turn++;
    },
    // `key` says everything `paint` shows, except the place. A symbol seen for
    // the first time is painted straight away: while the zoom or the counts
    // move, it may not come back.
    draw(context, key, symbol, paint) {
      let stamp = stamps.get(key);
      if (!stamp) { stamps.set(key, { canvas: null, turn }); paint(context, symbol); return; }
      const { a: unit } = context.getTransform();
      if (!stamp.canvas && stamp.turn < turn) {
        const { half, above, below } = symbol.box, canvas = document.createElement('canvas');
        stamp.ox = Math.round((half + PAD) * unit); stamp.oy = Math.round((above + PAD) * unit);
        canvas.width = 2 * stamp.ox; canvas.height = stamp.oy + Math.ceil((below + PAD) * unit);
        const own = canvas.getContext('2d');
        own.setTransform(unit, 0, 0, unit, stamp.ox, stamp.oy);
        own.imageSmoothingEnabled = context.imageSmoothingEnabled;
        paint(own, { ...symbol, x: 0, y: 0 });
        stamp.canvas = canvas;
      }
      stamp.turn = turn;
      if (!stamp.canvas) { paint(context, symbol); return; }
      context.save();
      context.resetTransform();
      context.drawImage(stamp.canvas, Math.round(symbol.x * unit) - stamp.ox, Math.round(symbol.y * unit) - stamp.oy);
      context.restore();
    },
    clear,
  };
}
