// What lies on the ground under the men, kept as one finished picture while the
// camera and the ground stay as they are: a new count of the men then lays one
// picture instead of painting every layer again.
export function createStill() {
  let canvas = null, kept = '', seen = '';
  return {
    // `key` changes whenever `paint()` would draw something else. True when it
    // had to paint. A view is kept from its second painting on, so a moving
    // camera copies nothing.
    draw(context, key, paint) {
      if (key === kept) {
        context.save();
        context.resetTransform();
        context.drawImage(canvas, 0, 0);
        context.restore();
        return false;
      }
      paint();
      kept = '';
      if (key === seen) {
        const { width, height } = context.canvas;
        canvas ??= document.createElement('canvas');
        // Setting a size takes new memory, which the browser gives back late.
        if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
        canvas.getContext('2d', { alpha: false }).drawImage(context.canvas, 0, 0);
        kept = key;
      }
      seen = key;
      return true;
    },
    clear() { kept = seen = ''; if (canvas?.width) canvas.width = canvas.height = 0; },
  };
}
