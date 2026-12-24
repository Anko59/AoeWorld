// A layer of the far view that lies still on the ground, kept as a picture
// somewhat wider than the screen: a pan moves the picture and paints nothing.
const MARGIN = 256;

// Whether a box of the plane, reaching `more` px further, touches the canvas.
export function touches(matrix, box, { width, height }, more = 0) {
  const [x0, y0, x1, y1] = placed(matrix, box);
  return x1 >= -more && x0 <= width + more && y1 >= -more && y0 <= height + more;
}

// The upright rectangle around a box of the plane, in pixels.
function placed({ a, b, c, d, e, f }, [x0, y0, x1, y1]) {
  const xs = [x0 * a + y0 * c, x1 * a + y0 * c, x0 * a + y1 * c, x1 * a + y1 * c].map(x => x + e);
  const ys = [x0 * b + y0 * d, x1 * b + y0 * d, x0 * b + y1 * d, x1 * b + y1 * d].map(y => y + f);
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

export function createPicture() {
  let canvas = null, style = '', painted = null, spoiled = [];
  // Paints again only the part of the picture where `boxes` lie.
  function mend(boxes, matrix, paint) {
    const { width, height } = canvas, shown = boxes.filter(box => touches(matrix, box, canvas, 1)).map(box => placed(matrix, box));
    if (!shown.length) return;
    const from = at => Math.max(0, Math.floor(Math.min(...shown.map(box => box[at]))) - 1);
    const to = (at, end) => Math.min(end, Math.ceil(Math.max(...shown.map(box => box[at]))) + 1);
    const x = from(0), y = from(1), context = canvas.getContext('2d');
    context.save();
    context.resetTransform();
    context.beginPath(); context.rect(x, y, to(2, width) - x, to(3, height) - y); context.clip();
    context.clearRect(0, 0, width, height);
    paint(context, matrix);
    context.restore();
  }
  return {
    // `matrix` places the plane on the screen; `revision` changes whenever
    // `paint(context, matrix)` would draw something else at the same place.
    draw(context, matrix, revision, paint) {
      const { width, height } = context.canvas, { a, b, c, d, e, f } = matrix;
      const next = [a, b, c, d, width, height].join();
      // The zoom still moves: a picture would not outlive this frame.
      if (next !== style) { style = next; painted = null; paint(context, matrix); return; }
      const kept = () => new DOMMatrix([a, b, c, d, painted.e + MARGIN, painted.f + MARGIN]);
      if (painted?.revision !== revision || Math.abs(e - painted.e) > MARGIN || Math.abs(f - painted.f) > MARGIN) {
        canvas ??= document.createElement('canvas');
        const w = width + 2 * MARGIN, h = height + 2 * MARGIN, to = canvas.getContext('2d');
        // Setting a size takes new memory, 15 MB for a full screen, which the
        // browser gives back late: a canvas that has its size is only wiped.
        if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
        else { to.resetTransform(); to.clearRect(0, 0, w, h); }
        painted = { revision, e, f };
        paint(to, kept());
      } else if (spoiled.length) mend(spoiled, kept(), paint);
      spoiled = [];
      const x = MARGIN - Math.round(e - painted.e), y = MARGIN - Math.round(f - painted.f);
      context.save();
      context.resetTransform();
      context.drawImage(canvas, x, y, width, height, 0, 0, width, height);
      context.restore();
    },
    // What lies in these boxes of the plane changed; the rest is as painted.
    spoil(boxes) { if (painted) spoiled.push(...boxes); },
    clear() { style = ''; painted = null; spoiled = []; if (canvas?.width) canvas.width = canvas.height = 0; },
  };
}
