// At four texels per tile a square has 270,400 pixels. Keep one square
// painting and the next ready, leaving the camera free to move. The next
// frame chooses the nearest missing squares again, even after a jump.
export function createPainter() {
  let worker = null, failed = false;
  const pending = [], ready = [];
  function stop() {
    worker?.terminate();
    worker = null;
    for (const { square } of [...pending, ...ready]) square.due = true;
    pending.length = ready.length = 0;
  }
  function fail() { failed = true; stop(); }
  return {
    stop,
    take: () => ready.splice(0),
    available: square => pending.length < 2 && !pending.some(job => job.square === square),
    start(key, square, land, counts) {
      if (failed) return false;
      try {
        const raster = worker ? null : land;
        if (!worker) {
          const thread = new Worker('/navigation/landscape/ground/worker.js', { type: 'module' });
          worker = thread;
          thread.onmessage = ({ data: pixels }) => {
            if (thread === worker) ready.push({ ...pending.shift(), pixels });
          };
          thread.onerror = thread.onmessageerror = event => {
            event.preventDefault();
            if (thread === worker) fail();
          };
        }
        // Only the counts are disposable. The coarser layer shares data.
        const { level, tiles, x, y, sides, data } = square;
        worker.postMessage({ raster, square: { level, tiles, x, y, sides, data }, counts },
          Object.values(counts).map(count => count.buffer));
        pending.push({ key, square });
        return true;
      } catch {
        // A browser that cannot start a module worker paints on the page.
        fail();
        return false;
      }
    },
  };
}
