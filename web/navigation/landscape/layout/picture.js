// A layer of the far view that lies still on the ground, kept as a picture
// somewhat wider than the screen: a pan moves the picture and paints nothing,
// until it leaves the margin and the picture gains the strip that is missing.
const MARGIN = 256;
// All pictures move by way of this canvas and swap with it. A canvas drawn onto
// itself takes 35 ms for a full screen in a browser that draws without the
// graphics card, one drawn onto another 5 ms. It goes with the first picture
// that is let go, and the next move makes it anew.
let spare = null;

function sized(canvas, width, height) {
  canvas ??= document.createElement('canvas');
  // Setting a size takes new memory, 15 MB for a full screen, which the
  // browser gives back late: a canvas that has its size is only wiped.
  if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
  else { const context = canvas.getContext('2d'); context.resetTransform(); context.clearRect(0, 0, width, height); }
  return canvas;
}
const free = canvas => { if (canvas) canvas.width = canvas.height = 0; };

// Whether a box of the plane, reaching `more` px further, touches the canvas,
// or the `part` of it (x0, y0, x1, y1 in pixels).
export function touches(matrix, box, { width, height }, more = 0, [left, top, right, bottom] = [0, 0, width, height]) {
  const [x0, y0, x1, y1] = placed(matrix, box);
  return x1 >= left - more && x0 <= right + more && y1 >= top - more && y0 <= bottom + more;
}

// The upright rectangle around a box of the plane, in pixels.
function placed({ a, b, c, d, e, f }, [x0, y0, x1, y1]) {
  const xs = [x0 * a + y0 * c, x1 * a + y0 * c, x0 * a + y1 * c, x1 * a + y1 * c].map(x => x + e);
  const ys = [x0 * b + y0 * d, x1 * b + y0 * d, x0 * b + y1 * d, x1 * b + y1 * d].map(y => y + f);
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

export function createPicture(margin = MARGIN) {
  let canvas = null, style = '', painted = null, spoiled = [];
  // Paints the part x0, y0, x1, y1 of the picture anew.
  function part(box, matrix, paint) {
    const [x0, y0, x1, y1] = box, context = canvas.getContext('2d');
    if (x1 <= x0 || y1 <= y0) return;
    context.save();
    context.resetTransform();
    context.beginPath(); context.rect(x0, y0, x1 - x0, y1 - y0); context.clip();
    context.clearRect(x0, y0, x1 - x0, y1 - y0);
    paint(context, matrix, box);
    context.restore();
  }
  // Paints again only the part of the picture where `boxes` lie.
  function mend(boxes, matrix, paint) {
    const { width, height } = canvas, shown = boxes.filter(box => touches(matrix, box, canvas, 1)).map(box => placed(matrix, box));
    if (!shown.length) return;
    const from = at => Math.max(0, Math.floor(Math.min(...shown.map(box => box[at]))) - 1);
    const to = (at, end) => Math.min(end, Math.ceil(Math.max(...shown.map(box => box[at]))) + 1);
    part([from(0), from(1), to(2, width), to(3, height)], matrix, paint);
  }
  // Moves the picture by whole pixels and paints what comes in at its edges.
  function move(dx, dy, matrix, paint) {
    const { width, height } = canvas, next = sized(spare, width, height);
    next.getContext('2d').drawImage(canvas, dx, dy);
    spare = canvas; canvas = next;
    const left = Math.max(0, dx), right = width + Math.min(0, dx);
    part([0, 0, left, height], matrix, paint);
    part([right, 0, width, height], matrix, paint);
    part([left, 0, right, dy], matrix, paint);
    part([left, height + dy, right, height], matrix, paint);
  }
  return {
    // `matrix` places the plane on the screen; `revision` changes whenever
    // `paint(context, matrix, box)` would draw something else at the same place;
    // only `box` (x0, y0, x1, y1 in pixels) of it is wanted.
    draw(context, matrix, revision, paint) {
      const { width, height } = context.canvas, { a, b, c, d, e, f } = matrix;
      const next = [a, b, c, d, width, height].join();
      // The zoom still moves: a picture would not outlive this frame.
      if (next !== style) { style = next; painted = null; paint(context, matrix, [0, 0, width, height]); return; }
      const kept = () => new DOMMatrix([a, b, c, d, painted.e + margin, painted.f + margin]);
      const dx = painted ? Math.round(e - painted.e) : 0, dy = painted ? Math.round(f - painted.f) : 0;
      if (painted?.revision !== revision || Math.abs(dx) >= width + margin || Math.abs(dy) >= height + margin) {
        const w = width + 2 * margin, h = height + 2 * margin;
        canvas = sized(canvas, w, h);
        painted = { revision, e, f };
        paint(canvas.getContext('2d'), kept(), [0, 0, w, h]);
      } else {
        if (Math.abs(dx) > margin || Math.abs(dy) > margin) {
          // The part of a pixel stays, so that old and new meet without a seam.
          painted.e += dx; painted.f += dy;
          move(dx, dy, kept(), paint);
        }
        if (spoiled.length) mend(spoiled, kept(), paint);
      }
      spoiled = [];
      const x = margin - Math.round(e - painted.e), y = margin - Math.round(f - painted.f);
      context.save();
      context.resetTransform();
      context.drawImage(canvas, x, y, width, height, 0, 0, width, height);
      context.restore();
    },
    // What lies in these boxes of the plane changed; the rest is as painted.
    spoil(boxes) { if (painted) spoiled.push(...boxes); },
    clear() { style = ''; painted = null; spoiled = []; if (canvas?.width) { free(canvas); free(spare); } },
  };
}
