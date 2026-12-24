// Whether the browser draws with a graphics card. The game runs without one,
// but slowly, and the page's own frame times do not say why.
const SLOW_MS = 6;
const NONE = 'none', SOFTWARE = /^none$|swiftshader|llvmpipe|softpipe|software|basic render/i;
// What was found, for the minute reports: the card's name and the time of one drawing.
export const drawing = { card: '', ms: 0 };

async function cardName() {
  const gl = document.createElement('canvas').getContext('webgl2');
  if (!gl) { // Only WebGPU can still reach a card.
    const adapter = await navigator.gpu?.requestAdapter();
    return adapter && !(adapter.info?.isFallbackAdapter ?? adapter.isFallbackAdapter) ? 'WebGPU' : NONE;
  }
  const named = gl.getExtension('WEBGL_debug_renderer_info');
  const name = gl.getParameter(named ? named.UNMASKED_RENDERER_WEBGL : gl.RENDERER);
  gl.getExtension('WEBGL_lose_context')?.loseContext();
  return String(name ?? '').replace(/[^\x20-\x7e]/g, '').slice(0, 120);
}

// The far view's land, 40 slanted squares: under 1 ms on a card, 11 to 22 ms
// without. The best of three leaves out a first upload and a busy moment.
function squares() {
  const canvas = document.createElement('canvas'), square = document.createElement('canvas');
  canvas.width = 1920; canvas.height = 1080; square.width = square.height = 512;
  const context = canvas.getContext('2d', { alpha: false }), paint = square.getContext('2d');
  if (!context || !paint) return 0;
  paint.fillStyle = '#564'; paint.fillRect(0, 0, 512, 512);
  context.setTransform(1.6, .8, -1.6, .8, 960, -300);
  let best = Infinity;
  for (let run = 0; run < 3; run++) {
    const started = performance.now();
    for (let i = 0; i < 40; i++) context.drawImage(square, i % 8 * 160, Math.floor(i / 8) * 160, 161, 161);
    best = Math.min(best, performance.now() - started);
  }
  canvas.width = canvas.height = square.width = square.height = 1;
  return best;
}

export async function checkDrawing(notice) {
  try { drawing.ms = squares(); drawing.card = await cardName(); } catch { return; /* The game tells of its own failures. */ }
  if (drawing.ms <= SLOW_MS && !SOFTWARE.test(drawing.card)) return;
  notice.hidden = false;
  // Over the start menu until the game begins, then 20 seconds more.
  const watch = new MutationObserver(play);
  function play() {
    if (document.body.dataset.startState !== 'game') return;
    watch.disconnect();
    setTimeout(() => { notice.hidden = true; }, 20_000);
  }
  watch.observe(document.body, { attributes: true, attributeFilter: ['data-start-state'] });
  play();
}
