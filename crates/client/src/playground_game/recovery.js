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
  // Camera links do not follow panning/zooming. Snapshot the live view;
  // startup failures have no view yet and retain the requested fragment.
  ['x', 'y', 'zoom'].forEach((key, index) => {
    if (view.length) params.set(key, String(view[index]));
  });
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
