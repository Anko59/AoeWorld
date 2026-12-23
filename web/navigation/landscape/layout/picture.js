// A layer of the far view that lies still on the ground, kept as a picture
// somewhat wider than the screen: a pan moves the picture and paints nothing.
const MARGIN = 256;

// Whether a box of the plane, reaching `more` px further, touches the canvas.
export function touches({ a, b, c, d, e, f }, [x0, y0, x1, y1], { width, height }, more = 0) {
  const xs = [x0 * a + y0 * c, x1 * a + y0 * c, x0 * a + y1 * c, x1 * a + y1 * c].map(x => x + e);
  const ys = [x0 * b + y0 * d, x1 * b + y0 * d, x0 * b + y1 * d, x1 * b + y1 * d].map(y => y + f);
  return Math.max(...xs) >= -more && Math.min(...xs) <= width + more && Math.max(...ys) >= -more && Math.min(...ys) <= height + more;
}

export function createPicture() {
  let canvas = null, style = '', painted = null;
  return {
    // `matrix` places the plane on the screen; `revision` changes whenever
    // `paint(context, matrix)` would draw something else at the same place.
    draw(context, matrix, revision, paint) {
      const { width, height } = context.canvas, { a, b, c, d, e, f } = matrix;
      const next = [a, b, c, d, width, height].join();
      // The zoom still moves: a picture would not outlive this frame.
      if (next !== style) { style = next; painted = null; paint(context, matrix); return; }
      if (painted?.revision !== revision || Math.abs(e - painted.e) > MARGIN || Math.abs(f - painted.f) > MARGIN) {
        canvas ??= document.createElement('canvas');
        // Setting the size also clears it.
        canvas.width = width + 2 * MARGIN; canvas.height = height + 2 * MARGIN;
        paint(canvas.getContext('2d'), new DOMMatrix([a, b, c, d, e + MARGIN, f + MARGIN]));
        painted = { revision, e, f };
      }
      const x = MARGIN - Math.round(e - painted.e), y = MARGIN - Math.round(f - painted.f);
      context.save();
      context.resetTransform();
      context.drawImage(canvas, x, y, width, height, 0, 0, width, height);
      context.restore();
    },
    clear() { style = ''; painted = null; if (canvas) canvas.width = canvas.height = 0; },
  };
}
