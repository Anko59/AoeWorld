import { reportStop } from './report.js';

const messages = {
  'panic': 'The game client crashed.',
  'wasm-trap': 'The game client crashed.',
  'out-of-memory': 'The game client ran out of memory.',
  'unhandled-error': 'The game client crashed.',
  'unhandled-rejection': 'The game client crashed.',
  'startup': 'The game client could not start.',
  'graphics-context': 'The graphics renderer stopped.',
  'frame-timeout': 'The game stopped responding.',
};

function errorText(error) {
  try {
    if (error == null) return '';
    const text = String(error);
    let stack;
    try { stack = error.stack; } catch { /* Keep the message alone. */ }
    if (typeof stack === 'string' && stack) {
      const stackText = stack.split('\n').slice(0, 5).join('\n').trim();
      if (stackText && stackText !== text && !stackText.startsWith(text))
        return text ? `${text}\n${stackText}` : stackText;
      if (stackText) return stackText;
    }
    return text;
  } catch { return ''; }
}

function errorLine(error) {
  try {
    if (error == null) return '';
    return String(error).split('\n')[0];
  } catch { return ''; }
}

function classify(error, fallback) {
  if (/out of memory|memory allocation.*failed|could not allocate memory|can.?t grow (wasm |webassembly )?memory/i.test(errorText(error)))
    return 'out-of-memory';
  if (globalThis.WebAssembly && error instanceof WebAssembly.RuntimeError) return 'wasm-trap';
  return fallback;
}

function installClientHealth() {
  const connection = document.getElementById('connection');
  const banner = document.getElementById('game-error');
  const message = document.getElementById('game-error-message');
  const timeoutBanner = document.getElementById('game-frame-timeout');
  const playground = document.getElementById('playground');
  document.getElementById('reload-game').addEventListener('click', event => {
    event.preventDefault();
    location.reload();
  });
  // A slow frame can finish after the worker has sounded the alarm. Keep
  // measuring real time even when a recording advances its own clock.
  const realTime = performance.now.bind(performance);
  let worker, timer, reveal, lastBeat = -Infinity, active = false;
  let heartbeat = 0;
  let away = false, firstFrame = false, fatal = false, lostCanvas = null;
  let reconnecting = false;
  try {
    worker = new Worker('/health/watchdog.js', { type: 'module' });
    worker.onmessage = event => stalled(event.data);
    worker.onerror = event => {
      event.preventDefault();
      worker.terminate();
      worker = undefined;
      renew(true);
    };
  } catch { /* A local timer and compositor can still show the failure. */ }

  function identity() {
    let token;
    try {
      if (playground.dataset.controllerReady === 'true')
        token = localStorage.getItem('aoeworld.resume-token') || undefined;
    } catch { /* Startup can fail before storage or a session is available. */ }
    return { token, renderer: playground.dataset.renderer };
  }

  function stalled(beat) {
    if (beat !== heartbeat || fatal || away || document.hidden || lostCanvas || reconnecting) return;
    show('frame-timeout');
  }

  function disarm() {
    heartbeat++;
    worker?.postMessage(null);
    clearTimeout(timer);
    reveal?.cancel();
    reveal = undefined;
  }

  function renew(force = false) {
    if (!active || fatal || away || document.hidden) return;
    const now = realTime();
    if (!force && now - lastBeat < 1000) return;
    lastBeat = now;
    const delay = firstFrame ? 15_000 : 60_000;
    const next = { ...identity(), delay, beat: ++heartbeat };
    if (worker) worker.postMessage(next);
    else {
      clearTimeout(timer);
      timer = setTimeout(() => {
        stalled(next.beat);
        void reportStop({ reason: 'frame-timeout', ...identity() });
      }, delay);
    }
    // Keep an already-painted opacity animation on the compositor. It can
    // reveal the warning even when the game cannot execute another JS task.
    if (!reveal) reveal = timeoutBanner.animate(
      [{ opacity: 0 }, { opacity: 1 }],
      { duration: delay, easing: 'steps(1, end)', fill: 'forwards' },
    );
    if (reveal.effect.getTiming().duration !== delay)
      reveal.effect.updateTiming({ duration: delay });
    reveal.currentTime = 0;
  }

  function show(reason, detail = '') {
    banner.dataset.clientStop = reason;
    message.textContent = [messages[reason], detail && `(${detail})`, 'Reload the page to continue.']
      .filter(Boolean).join(' ');
    banner.hidden = false;
  }

  function fail(reason, error, reported = false) {
    if (fatal || away) return;
    fatal = true;
    disarm();
    banner.dataset.clientFatal = 'true';
    const detail = errorText(error);
    const visibleDetail = errorLine(error);
    const unsupported = document.getElementById('unsupported');
    // Keep the startup diagnostic available to callers. The reload banner owns the alert.
    unsupported.hidden = true;
    if (!firstFrame)
      unsupported.textContent = `Unable to start AoeWorld: ${visibleDetail || messages[reason]}`;
    show(reason, reason === 'startup' ? visibleDetail : '');
    connection.textContent = firstFrame ? 'Client crashed. Reload.' : 'Unavailable';
    connection.parentElement.classList.remove('connected');
    if (error !== undefined) console.error('AoeWorld client stopped', reason, error);
    if (!reported) void reportStop({ reason, detail, ...identity() });
  }

  window.addEventListener('error', event => {
    // The browser only moves the remaining size changes to its next frame.
    if (!event.error && event.message?.startsWith('ResizeObserver loop')) return;
    const error = event.error ?? event.message;
    fail(classify(error, 'unhandled-error'), error);
  });
  window.addEventListener('unhandledrejection', event => {
    fail(classify(event.reason, 'unhandled-rejection'), event.reason);
  });
  document.addEventListener('contextlost', event => {
    if (active && event.target === document.getElementById('scene')) fail('graphics-context');
  }, true);
  document.addEventListener('webglcontextlost', event => {
    if (!active || fatal || away || lostCanvas || event.target !== document.getElementById('scene')) return;
    lostCanvas = event.target;
    show('graphics-context');
    void reportStop({ reason: 'graphics-context', ...identity() });
  }, true);
  document.addEventListener('aoe-renderer-restored', event => {
    if (fatal || !lostCanvas || event.target !== lostCanvas) return;
    lostCanvas = null;
    delete banner.dataset.clientStop;
    banner.hidden = true;
  }, true);
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) disarm();
    else renew(true);
  });
  window.addEventListener('pagehide', () => { away = true; disarm(); });
  window.addEventListener('pageshow', () => { away = false; renew(true); });

  const health = {
    start() {
      if (fatal) return false;
      active = true;
      renew(true);
      return true;
    },
    frame() {
      if (fatal) return false;
      if (banner.dataset.clientStop === 'frame-timeout') {
        delete banner.dataset.clientStop;
        banner.hidden = true;
        renew(true);
      }
      if (!firstFrame) {
        firstFrame = true;
        renew(true);
        if (reconnecting) setTimeout(() => {
          if (fatal || lostCanvas || !reconnecting) return;
          reconnecting = false;
          delete banner.dataset.clientStop;
          banner.hidden = true;
        }, 5000);
      } else renew();
      return true;
    },
    fail(reason, error) { fail(classify(error, reason), error); },
    recovered() {
      if (fatal) return;
      reconnecting = true;
      banner.dataset.clientStop = 'graphics-context';
      message.textContent = 'The graphics renderer stopped. AoeWorld is reconnecting with a compatible renderer.';
      banner.hidden = false;
    },
    graphics(error, recovering) {
      const reason = classify(error, 'graphics-context');
      if (recovering) {
        if (away || fatal) return;
        show(reason);
        return reportStop({ reason, detail: errorText(error), ...identity() });
      } else if (lostCanvas) {
        fail(reason, error, true);
      } else fail(reason, error);
    },
  };
  window.aoeClientHealth = health;
  return health;
}

const health = installClientHealth();
health.start();
document.getElementById('game-bootstrap').addEventListener('error', () => {
  health.fail('startup', new Error('Unable to load the game scripts'));
});
