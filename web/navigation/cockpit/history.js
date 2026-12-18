const compact = value => value >= 1e6 ? `${+(value / 1e6).toFixed(1)}M` : value >= 1e3 ? `${+(value / 1e3).toFixed(1)}k` : String(+value.toFixed(2));

export function clock(tick, hz) {
  const seconds = Math.floor(tick / hz), minutes = Math.floor(seconds / 60);
  const ss = String(seconds % 60).padStart(2, '0');
  return minutes < 60 ? `${minutes}:${ss}` : `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}:${ss}`;
}

export const bounds = { left: 36, right: 8 };

export function drawChart(canvas, series, range, { normalize = false, percent = false } = {}) {
  const ratio = Math.min(2, window.devicePixelRatio || 1);
  const width = canvas.clientWidth || 300, height = canvas.clientHeight || 96;
  canvas.width = Math.round(width * ratio);
  canvas.height = Math.round(height * ratio);
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const { left, right } = bounds, top = 9, bottom = 16;
  const w = Math.max(1, width - left - right), h = height - top - bottom;
  const x = tick => left + w * (tick - range.from) / Math.max(1, range.until - range.from);
  const peaks = series.map(({ points }) => points.reduce((max, [, value]) => Math.max(max, value ?? 0), 0));
  const max = normalize ? 1 : niceMax(Math.max(percent ? 0.0001 : 1, ...peaks));
  const y = value => top + h - h * value / max;

  ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  ctx.font = "10px 'Linux Libertine', serif";
  ctx.textBaseline = 'middle';
  ctx.textAlign = 'right';
  ctx.strokeStyle = '#3a2d1a40';
  ctx.fillStyle = '#4a3a22';
  for (const fraction of [0, .5, 1]) {
    const line = y(max * fraction);
    ctx.beginPath(); ctx.moveTo(left, line + .5); ctx.lineTo(left + w, line + .5); ctx.stroke();
    const label = max * fraction;
    ctx.fillText(normalize ? `${fraction * 100}%` : percent ? `${+label.toPrecision(3)}%` : compact(label), left - 4, line);
  }
  ctx.textBaseline = 'alphabetic';
  ctx.textAlign = 'left';
  ctx.fillText(clock(range.from, range.hz), left, height - 2);
  ctx.textAlign = 'right';
  ctx.fillText(clock(range.until, range.hz), left + w, height - 2);

  ctx.save();
  ctx.beginPath(); ctx.rect(left, top - 2, w + 1, h + 4); ctx.clip();
  ctx.fillStyle = '#6a573222';
  for (const [start, end] of range.gaps) {
    ctx.fillRect(x(start), top, x(end) - x(start), h);
  }
  for (const [i, { points, colour }] of series.entries()) {
    let connected = false;
    const scale = normalize ? Math.max(1, peaks[i]) : 1;
    ctx.strokeStyle = colour; ctx.fillStyle = colour; ctx.lineWidth = 2;
    ctx.beginPath();
    for (const [tick, value, breaks] of points) {
      if (value == null) { connected = false; continue; }
      const px = x(tick), py = y(value / scale);
      if (!connected || breaks) {
        ctx.fillRect(px - 1, py - 1, 2, 2);
        ctx.moveTo(px, py);
      } else ctx.lineTo(px, py);
      connected = true;
    }
    ctx.stroke();
  }
  ctx.restore();
}

function niceMax(value) {
  const base = 10 ** Math.floor(Math.log10(value));
  for (const step of [1, 2, 2.5, 5, 10]) if (value <= base * step) return base * step;
  return value;
}

// Each archive bucket already has a representative end reading. Drawing its
// extrema in sequence reintroduces spikes as buckets get wider at overview scale.
export function historyPoints(rows, source, range, smooth) {
  const points = [];
  for (const row of rows) {
    const samples = source(row);
    const sample = samples?.at(-1);
    if (!sample) continue;
    const [tick, value] = sample;
    const first = samples[0];
    if (!points.length && first[0] >= range.from && first[0] < tick) points.push([...first, true]);
    const prior = points.at(-1);
    const split = !prior || prior[1] == null || range.gaps.some(([start, end]) => prior[0] < end && start < tick);
    points.push([tick, value, split]);
  }
  if (!smooth) return points;
  // A three-bucket weighted average smooths local zigzags without inventing
  // readings at either end of a recorded run.
  return points.map(([tick, value, split], i) => {
    const next = points[i + 1];
    if (split || value == null || !next || next[1] == null || next[2]) return points[i];
    return [tick, (points[i - 1][1] + 2 * value + next[1]) / 4, split];
  });
}

// Deliveries arrive in loads of 10-20, so one five-second sample swings
// wildly. Each row's rate becomes the mean over the contiguous rows that end
// within the last `seconds` of elapsed time (at least the row itself). `span`
// holds the measured ticks and villager-ticks each rate was divided by: the
// window is bounded by measured ticks, and each rate is weighted by its own
// divisor, so a short or partial row never counts as a whole one.
export function averageRates(rows, hz, seconds = 60) {
  const target = seconds * hz;
  rows.forEach((row, i) => {
    row.average = {};
    for (const [key, slot] of [['rate', 0], ['productivity', 1]]) {
      if (!row[key] || !row.span?.[slot]) continue;
      const sums = [0, 0, 0, 0];
      let elapsed = 0, weight = 0, edge = row.tick;
      for (let j = i; j >= 0 && elapsed < target; j--) {
        const earlier = rows[j];
        if (!earlier[key] || !earlier.span?.[slot] || earlier.tick !== edge) break;
        edge = earlier.start;
        elapsed += earlier.span[0];
        weight += earlier.span[slot];
        for (let k = 0; k < 4; k++) sums[k] += earlier[key][k] * earlier.span[slot];
      }
      row.average[key] = sums.map(sum => sum / weight);
    }
  });
  return rows;
}
