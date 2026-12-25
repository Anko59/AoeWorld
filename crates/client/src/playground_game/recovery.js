const reasonKey = 'aoeworld.renderer-recovery';

export function report() {
  try {
    const reason = sessionStorage.getItem(reasonKey);
    if (reason !== null) {
      console.warn(`WebGPU failed: ${reason}; falling back to WebGL2`);
      sessionStorage.removeItem(reasonKey);
      window.aoeClientHealth?.recovered();
    }
  } catch { /* Storage may be disabled; recovery still works. */ }
}

export function graphics_failure(reason) {
  window.aoeClientHealth?.graphics(reason, false);
}

export function restart_renderer(reason, view) {
  const reported = window.aoeClientHealth?.graphics(reason, true);
  console.error(`WebGPU failed: ${reason}; falling back to WebGL2 (restarting renderer)`);
  try { sessionStorage.setItem(reasonKey, Array.from(reason).slice(0, 4096).join('')); }
  catch { /* A fresh document can recover without persisted diagnostics. */ }
  const params = new URLSearchParams(location.hash.slice(1));
  const screen = document.body.dataset.startState;
  if (['menu', 'setup', 'load'].includes(screen)) {
    // Only a restart sets this mark: `renderer` alone opens the game directly,
    // the mark brings the player back to the start screens (sequence.js).
    params.set('restart', screen === 'setup' ? 'setup' : 'menu');
    // A shared link names a place; the player may have picked another one since.
    if (params.has('map')) {
      const [latitude, longitude] = ['start-latitude', 'start-longitude']
        .map(id => document.getElementById(id).value);
      params.set('map', `${latitude},${longitude}`);
    }
  } else {
    params.delete('restart');
    // Camera links do not follow panning/zooming. Snapshot the live view;
    // startup failures have no view yet and retain the requested fragment.
    ['x', 'y', 'zoom'].forEach((key, index) => {
      if (view.length) params.set(key, String(view[index]));
    });
  }
  params.set('renderer', 'webgl2');
  const reload = () => {
    location.hash = params.toString();
    location.reload();
  };
  if (reported) {
    // Let the failure reach the server before navigation when the local
    // connection responds promptly. Graphics recovery still has a deadline.
    void Promise.race([reported, new Promise(resolve => setTimeout(resolve, 250))]).then(reload);
  } else reload();
}
