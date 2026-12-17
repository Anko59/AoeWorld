// Production queue maths and markup shared by the selection's Overview and
// Details views (Task #2003). A unit is {low, high, kind, seconds}: `seconds`
// is what is still to come (the head's remainder, or the full duration).

const LINEAR_END = 360;    // the first six minutes are drawn to a linear scale...
const LINEAR_SHARE = 0.78; // ...over this share of the axis; the rest is compressed.

export const clock = seconds => {
  const whole = Math.max(0, Math.round(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
};

// Consecutive units of one kind form a batch: one run on the timeline.
export function batchesOf(units) {
  const batches = [];
  let start = 0;
  units.forEach((unit, first) => {
    const last = batches.at(-1);
    if (last && last.kind === unit.kind) {
      last.count++;
      last.units.push(unit.seconds);
      last.lastLow = unit.low;
      last.lastHigh = unit.high;
      last.seconds += unit.seconds;
    } else {
      batches.push({ kind: unit.kind, low: unit.low, high: unit.high, lastLow: unit.low, lastHigh: unit.high, first, start, count: 1, units: [unit.seconds], seconds: unit.seconds });
    }
    start += unit.seconds;
  });
  return batches;
}

// Fraction of the axis (0..1) at time t, for a queue that ends at `end` seconds.
export function axisAt(t, end) {
  if (t <= LINEAR_END) return LINEAR_SHARE * t / LINEAR_END;
  return LINEAR_SHARE + (1 - LINEAR_SHARE) * (t - LINEAR_END) / Math.max(1, end - LINEAR_END);
}

// Minute marks: every minute while linear, every 15 minutes once compressed.
export function marksFor(end) {
  const marks = [];
  for (let t = 60; t <= Math.min(end, LINEAR_END); t += 60) marks.push(t);
  for (let t = 900; t <= end; t += 900) if (t > LINEAR_END) marks.push(t);
  return marks;
}

const pct = fraction => `${(fraction * 100).toFixed(2)}%`;

// Timeline markup: one button per batch (the cancel target) with ×count, a tick
// per unit boundary, the head batch underlined, and the axis with its marks.
export function timelineMarkup(batches, end, { art, name, building }) {
  // Reserve 36px per cancel target even on the narrowest (180px) axis.
  const rowEnds = [];
  const runs = batches.map((batch, index) => {
    const left = axisAt(batch.start, end);
    const width = axisAt(batch.start + batch.seconds, end) - left;
    let row = rowEnds.findIndex(right => right <= left);
    if (row < 0) row = rowEnds.length;
    rowEnds[row] = left + Math.max(width, 36 / 180);
    let at = batch.start;
    const ticks = batch.units.slice(0, -1).map(seconds => {
      at += seconds;
      const rel = width > 0 ? (axisAt(at, end) - left) / width : 0;
      return `<i style="left:${pct(rel)}"></i>`;
    }).join('');
    const label = `${name(batch.kind)} ×${batch.count}`;
    return `<button type="button" class="tl-run${batch.kind < 0 ? ' research' : ''}${index === 0 ? ' current' : ''}"
      style="--row:${row};--left:${pct(left)};--end:${pct(left + width)}" data-production="${batch.low},${batch.high},${building}"
      data-kind="${batch.kind}" data-last="${batch.lastLow},${batch.lastHigh}"
      title="${label} · wheel up adds one, wheel down removes one, right-click cancels" aria-label="${label}">${art(batch.kind)}<b>×${batch.count}</b>${ticks}</button>`;
  }).join('');
  const marks = marksFor(end).map(t => `<span class="tl-mark" style="left:${pct(axisAt(t, end))}">${clock(t)}</span>`).join('');
  return `<div class="tl-track" style="--rows:${rowEnds.length}">${runs}</div><div class="tl-axis">${marks}<span class="tl-end">queue ends ${clock(end)}</span></div>`;
}
