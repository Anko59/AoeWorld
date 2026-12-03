// One monotonic loading bar for the whole of map creation (web/start/README.md).
//
// The stages below run in this order: the map job's own phases, the match
// build, then the terrain wait. Each has an expected duration, scaled by map
// size and opponents and calibrated by this machine's recent runs. These seed
// both the time estimate and the monotonic bar before the first server count.
import { wholeWorldSide } from './world-picker.js';

export const STAGES = [
  // Measured 2026-11-06, Paris 480 km, 7 opponents, a busy 12-core machine
  // (load 15-20), and 2026-12-02, Asia at 480, 1,920 and 10,000 km.
  // Source stages grow more slowly than geographic area as sample grids are bounded.
  ['queued', 500, 0, 0],
  ['preparing_sources', 5000, 0, 0], // warm source estimate was 3 s for Asia
  ['downloading_source', 20000, 0.25, 0], // prior when a source download is needed
  ['sampling_overview', 14000, 0.25, 0], // 14 s at 480 km, 58 s at 10,000 km
  ['sampling_water', 100000, 0.35, 0], // 69–102 s at 480 km, 170 s at 1,920 km
  ['building_pyramids', 20000, 0.25, 0], // prior for preparation modes that build pyramids
  ['publishing_package', 110000, 1, 0], // includes province generation (114 s at 480 km, 419 s at 1,920 km / 60:1)
  ['verifying_package', 1500, 0, 0], // measured 1.4 s
  ['building_navigation', 80000, 1, 0], // new map only, scaled by area; measured 118 s at 480 km, 6 s at 120 km (was 18 min / 76 s)
  ['activating', 300, 0, 0],
  ['opening_map', 600, 1, 0], // measured 0.5 s
  ['placing_villages', 1000, 0, 1], // measured 1.0 s
  ['starting_ai', 1000, 0, 1], // skipped in the run: under 0.5 s
  ['connecting_ai', 700, 0, 1], // measured 0.7 s
  ['opening_terrain', 6000, 0, 0], // see README: the measured wait included a hidden pane
];
const REFERENCE = { size: 480, compression: 30, opponents: 7 };
const HISTORY_KEY = 'aoeworld.load-history';
const RUNS_KEPT = 6;
const CEILING = 0.995; // Only the real finish reaches 100%.
const SMOOTHING_MS = 450;
const PRIOR_SHARE = 0.08; // Of the expected total: shrinks the speed ratio toward 1 while little is seen.

const index = key => STAGES.findIndex(stage => stage[0] === key);
const lastPreparationStage = index('building_navigation');
const isPreparationStage = at => at > 0 && at <= lastPreparationStage;
const clamp = (value, low, high) => Math.min(high, Math.max(low, value));
const median = values => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted.length ? sorted[Math.floor(sorted.length / 2)] : 1;
};

/** Expected duration of one stage for a request, before calibration. */
export function expectedMs(key, { size, opponents, compression, signature }) {
  const stage = STAGES[index(key)];
  if (!stage) return 3000;
  const [, base, sizePower, opponentPower] = stage;
  const nominalSize = Math.max(size, 1);
  const geographicSize = Math.min(nominalSize, wholeWorldSide / 1000);
  // The recorded request signature carries the selected compression.
  const scale = compression ?? (typeof signature === 'string' ? Number(signature.split('|')[3]) : NaN);
  const tileCompression = Number.isFinite(scale) && scale >= 1 ? scale : REFERENCE.compression;
  const scaledSize = ['publishing_package', 'building_navigation', 'opening_map'].includes(key)
    ? nominalSize * REFERENCE.compression / tileCompression / REFERENCE.size
    : geographicSize / REFERENCE.size;
  const scaledOpponents = Math.max(opponents, 1) / REFERENCE.opponents;
  return base * scaledSize ** (sizePower * 2) * scaledOpponents ** opponentPower;
}

export function loadHistory(storage) {
  try {
    const runs = JSON.parse(storage.getItem(HISTORY_KEY));
    return Array.isArray(runs) ? runs.filter(run => run && run.stages && typeof run.stages === 'object'
      && Number.isFinite(run.size) && run.size > 0 && Number.isFinite(run.opponents) && run.opponents >= 0
      && (run.compression === undefined || (Number.isFinite(run.compression) && run.compression > 0))).slice(-RUNS_KEPT) : [];
  } catch { return []; }
}

/** Machine speed per stage: median of recorded / default over recent runs. */
function calibration(history, key, request) {
  const preparation = isPreparationStage(index(key));
  const measured = history.filter(run => Number.isFinite(run.stages[key]) && run.stages[key] > 0
    && (!preparation || run.cached !== true));
  const sameSize = measured.filter(run => run.size === request.size);
  const ratios = (sameSize.length ? sameSize : measured)
    .map(run => run.stages[key] / expectedMs(key, run));
  const ratio = median(ratios);
  // Keep the measurements from the same footprint size, even when the
  // extrapolation from the small reference map was far from that workload.
  return sameSize.length ? ratio : clamp(ratio, 0.2, 8);
}

export function createProgressModel({ now, storage, request }) {
  const history = loadHistory(storage);
  const run = { size: request.size, compression: request.compression, opponents: request.opponents, signature: request.signature, stages: {} };
  // The same request last time completed its map stages at once: a stored map.
  const comparable = history.filter(entry => request.signature && entry.signature === request.signature
    && entry.size === request.size && entry.opponents === request.opponents);
  const expectingReuse = comparable.at(-1)?.cached === true;
  const weight = STAGES.map(([key]) => expectedMs(key, request) * calibration(history, key, request));
  const skipped = STAGES.map((_, at) => expectingReuse && isPreparationStage(at));
  const actual = STAGES.map(() => null);
  const started = now();
  let current = 0;
  let stageStart = started;
  let counts = null;
  let measuredTail = null;
  let shown = 0;
  let last = started;
  let finished = false;
  let activated = false;
  let preparedSources = false;
  const trace = [];
  let traced = -1e9;

  function enter(key) {
    const next = index(key);
    if (next <= current || next < 0) return false; // A repeated or older phase never rewinds.
    const t = now();
    actual[current] = t - stageStart;
    for (let at = current + 1; at < next; at++) skipped[at] = true;
    skipped[next] = false;
    // A worker phase before navigation means the server is building the map.
    if (next < lastPreparationStage) {
      if (expectingReuse && !preparedSources) {
        for (let at = next + 1; at <= lastPreparationStage; at++) skipped[at] = false;
      }
      preparedSources = true;
    }
    if (key === 'activating') activated = true;
    current = next;
    const tails = comparable.filter(entry => entry.stages[key] > 0
      && (current >= lastPreparationStage || entry.cached !== true)).map(entry =>
      STAGES.slice(current + 1).reduce((sum, [stage]) => {
        const measured = entry.stages[stage];
        return sum + (Number.isFinite(measured) && measured > 0 ? measured : 0);
      }, 0));
    measuredTail = tails.length && tails.every(tail => tail > 0) ? median(tails) : null;
    stageStart = t;
    counts = null;
    return true;
  }
  function update(key, completed, total) {
    enter(key);
    if (index(key) !== current) return;
    if (!(Number.isSafeInteger(completed) && Number.isSafeInteger(total) && total > 0)) return;
    const fraction = clamp(completed / total, 0, 1);
    const t = now();
    if (!counts || counts.total !== total || fraction < counts.fraction) {
      counts = { fraction, at: t, rate: 0, total, firstFraction: fraction, firstAt: t };
    } else if (fraction > counts.fraction) {
      const dt = t - counts.at;
      if (dt > 0) counts.rate = 0.6 * (fraction - counts.fraction) / dt + 0.4 * counts.rate;
      counts.fraction = fraction;
      counts.at = t;
    }
  }
  function stageEta(t) {
    if (!counts) return null;
    if (counts.fraction === 1) return 0;
    const advanced = counts.fraction - counts.firstFraction;
    const measuredMs = counts.at - counts.firstAt;
    if (advanced <= 0 || measuredMs <= 0) return null;
    // Include time without progress, so a stalled worker cannot count down to zero.
    return Math.round((1 - counts.fraction) * (t - counts.firstAt) / advanced);
  }
  function stageFraction(t) {
    const expected = weight[current];
    if (counts) {
      const ahead = counts.rate > 0 ? counts.rate * (t - counts.at) : 0;
      return clamp(counts.fraction + Math.min(ahead, 1 / counts.total), 0, CEILING);
    }
    const x = (t - stageStart) / expected;
    return x < 0.9 ? x : 0.9 + 0.09 * (1 - Math.exp(-(x - 0.9) / 0.5));
  }
  function barEstimate(t, currentEta) {
    const elapsed = t - started;
    const p = stageFraction(t);
    const inStage = t - stageStart;
    const prior = PRIOR_SHARE * weight.reduce((sum, ms, at) => sum + (skipped[at] ? 0 : ms), 0);
    let seen = prior;
    let expectedSeen = prior;
    for (let at = 0; at < current; at++) {
      if (skipped[at] || actual[at] === null) continue;
      seen += actual[at];
      expectedSeen += weight[at];
    }
    if (inStage > weight[current]) { seen += inStage; expectedSeen += weight[current]; }
    const ratio = clamp(seen / expectedSeen, 0.15, 6);
    let remaining = weight[current] > 0 ? Math.max(weight[current] * (1 - p), 0.25 * weight[current] * (inStage > weight[current] ? 1 : 0)) * ratio : 0;
    remaining = currentEta ?? remaining;
    if (measuredTail !== null) remaining += measuredTail;
    else for (let at = current + 1; at < STAGES.length; at++) if (!skipped[at]) remaining += weight[at] * ratio;
    return { elapsed, remaining };
  }
  function sample() {
    const t = now();
    const dt = Math.max(0, t - last);
    last = t;
    if (finished) { shown = Math.min(1, shown + dt / 400); return { fraction: shown, etaMs: 0, etaScope: 'run', stage: STAGES[current][0] }; }
    const currentEta = stageEta(t);
    const { elapsed, remaining } = barEstimate(t, currentEta);
    const target = clamp(elapsed / Math.max(1, elapsed + remaining), 0, CEILING);
    // Ease toward the target; when it dips below, creep asymptotically instead.
    const eased = shown + (target - shown) * (1 - Math.exp(-dt / SMOOTHING_MS));
    const creep = shown + (CEILING - shown) * Math.min(dt, 1000) / Math.max(remaining * 3, 20000);
    shown = Math.max(shown, Math.min(CEILING, Math.max(eased, creep)));
    const etaMs = Math.round(remaining);
    if (t - traced >= 1000) { traced = t; trace.push({ at: Math.round(elapsed), shown: +shown.toFixed(4), eta: etaMs, stage: STAGES[current][0] }); }
    return { fraction: shown, etaMs, etaScope: 'run', stage: STAGES[current][0] };
  }
  /** The game opened: remember how long each observed stage took. */
  function finish() {
    if (finished) return;
    const t = now();
    actual[current] = t - stageStart;
    finished = true;
    STAGES.forEach(([key], at) => { if (!skipped[at] && actual[at] !== null) run.stages[key] = Math.round(actual[at]); });
    // Reuse may still spend time preparing the stored map’s navigation index.
    run.cached = activated && !preparedSources;
    run.total = Math.round(t - started);
    if (request.record === false) return; // Resuming can start midway through an existing stage.
    try { storage.setItem(HISTORY_KEY, JSON.stringify([...history, run].slice(-RUNS_KEPT))); } catch { /* Estimates fall back to defaults. */ }
  }
  return { update, sample, finish, trace, run, weights: () => STAGES.map(([key], at) => [key, Math.round(weight[at]), skipped[at]]) };
}

/** "about 1 min 20 s" in steps that do not flicker. */
export function formatRemaining(ms) {
  const seconds = Math.round(ms / 1000);
  if (seconds < 4) return 'a few moments';
  if (seconds < 60) return `about ${Math.max(5, Math.round(seconds / 5) * 5)} s`;
  const rounded = Math.round(seconds / 10) * 10;
  const minutes = Math.floor(rounded / 60);
  return rounded % 60 ? `about ${minutes} min ${rounded % 60} s` : `about ${minutes} min`;
}
