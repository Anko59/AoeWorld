/* global window, performance */
// The arena and the renderer share game time. Wall time is only a limit on
// how long to wait for the next picture, never a measure of game time.
export function samples(hz, fps, seconds) {
  // Start two ticks into the interpolation buffer. Take every intervening
  // simulation step, even at rates above the film's.
  return Array.from({ length: seconds * fps + 1 }, (_, n) => ({
    at: n / fps,
    steps: Math.floor((n * hz) / fps) + 2,
  }));
}

// Install after startup so loading, the watchdog and the browser keep
// their real clocks. Network updates use performance.now(), drawing uses
// the argument to requestAnimationFrame. Freeze both between exposures.
export function installClock() {
  const start = performance.now();
  let time = start;
  const request = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (draw) => request(() => draw(time));
  performance.now = () => time;
  window.filmAt = (ms) => (time = start + ms);
  window.aoePresented = (tick, drawn) => {
    window.lastPicture = { tick, drawn };
  };
}

export async function expose(page, tick, ms) {
  const time = await page.evaluate((ms) => window.filmAt(ms), ms);
  await page.waitForFunction(
    ({ tick, time }) =>
      window.lastPicture?.tick === tick && window.lastPicture.drawn === time,
    { tick, time },
    { timeout: 120_000 },
  );
}
