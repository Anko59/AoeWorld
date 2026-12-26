// The charts of the site: draws the points of the page's JSON block for the
// period and the scale the reader chose, and remembers the choice.
const SVG = 'http://www.w3.org/2000/svg';
const DAY = 86400000;
const EDGE = 3;
// Fewer games than this on a new place say nothing about a change.
const FEW = 4;
const block = document.getElementById('points');
const data = block ? JSON.parse(block.textContent) : { graphs: {}, runs: {}, places: [], pulls: {} };
const form = document.querySelector('.settings');
const choice = { period: '0', scale: false, unit: false };
const seen = new Set();

for (const runs of Object.values(data.runs)) for (const run of runs) run.time = Date.parse(run[0]);
const latest = Math.max(0, ...Object.values(data.runs).flatMap((runs) => runs.map((run) => run.time)));

function make(tag, attributes, ...children) {
  const node = tag in { svg: 1, path: 1, line: 1, text: 1, circle: 1, rect: 1 } ? document.createElementNS(SVG, tag) : document.createElement(tag);
  for (const [name, value] of Object.entries(attributes ?? {})) node.setAttribute(name, value);
  node.append(...children);
  return node;
}

function show(value, share) {
  if (share) return `${(value / 10).toFixed(1)}%`;
  const size = Math.abs(value);
  for (const [step, letter] of [
    [1e9, 'B'],
    [1e6, 'M'],
    [1e3, 'k'],
  ]) {
    if (size >= step && size >= 1e4) return `${(value / step).toFixed(size / step >= 100 ? 0 : size / step >= 10 ? 1 : 2)}${letter}`;
  }
  if (Number.isInteger(value)) return value.toLocaleString('en-GB');
  return size >= 100 ? value.toFixed(0) : String(Number(value.toPrecision(3)));
}
const date = (time, long) => new Date(time).toLocaleString('en-GB', { day: 'numeric', month: 'short', timeZone: 'UTC', ...(long ? { hour: '2-digit', minute: '2-digit' } : {}) });
const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  const half = sorted.length >> 1;
  return sorted.length % 2 ? sorted[half] : (sorted[half - 1] + sorted[half]) / 2;
};

/** The points of one line in the chosen period, on the chosen scale. */
function points(graph, line, scaled) {
  const runs = data.runs[graph.r] ?? [];
  const perUnit = choice.unit && graph.d;
  const factors = perUnit ? graph.g : graph.f;
  const from = choice.period === '0' ? -Infinity : latest - Number(choice.period) * DAY;
  const out = [];
  line.v.forEach((raw, index) => {
    const run = runs[index];
    if (raw === null || run.time < from || (perUnit && !run[3])) return;
    const measured = perUnit ? (raw * 1000) / run[3] : raw;
    const factor = run[1] === null ? null : factors?.[run[1]];
    const value = scaled && factor ? measured * factor[0] : measured;
    // A line goes on through another place or size of the game only on one scale,
    // and never through another way of counting instructions.
    const way = graph.c ? `/${run[6]}` : '';
    const visit = `${run[5]}${way}`;
    out.push({ run, measured, value, visit, part: scaled && factor ? `g${factor[1]}${way}` : visit });
  });
  return out;
}

/** The middle of the last games against the middle of the first, on the latest place only. */
function moved(graph) {
  const all = points(graph, graph.l[0], false);
  const { run, visit } = all.at(-1);
  const place = data.places[run[1]];
  const list = all.filter((point) => point.visit === visit);
  if (graph.q) return null;
  if (place && list.length < FEW && list.length < all.length) {
    const before = all[all.indexOf(list[0]) - 1]?.run;
    const anew = graph.c && before?.[5] === run[5];
    return { why: anew ? 'counted anew' : place, since: date(list[0].run.time) };
  }
  if (list.length < 2) return null;
  // Percents of a zero or of a handful say nothing (as `telling` in scale.rs).
  const counts = list.map((point) => point.value);
  if (place && (Math.min(...counts) <= 0 || (counts.every(Number.isInteger) && Math.max(...counts) < 20))) return null;
  const edge = Math.min(EDGE, list.length >> 1);
  const first = median(list.slice(0, edge).map((p) => p.value));
  const last = median(list.slice(-edge).map((p) => p.value));
  const since = date(list[0].run.time);
  // A share moves by points: from 50% to 60% is 10 points, not 20%.
  const points100 = graph.s ? (last - first) / 10 : graph.u.startsWith('%') ? last - first : null;
  if (points100 !== null) return { amount: points100, unit: ' points', since, place };
  return first > 0 ? { amount: (last / first - 1) * 100, unit: '%', since, place } : null;
}

function steps(low, high) {
  const raw = (high - low) / 3 || 1;
  const power = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((n) => n * power).find((n) => n >= raw);
  const out = [];
  for (let at = Math.floor(low / step); at * step < high + step * 0.999; at++) out.push(Number((at * step).toPrecision(12)));
  return out;
}

const COLOURS = [1, 2, 3, 4, 5, 6, 7, 8].map((n) => `var(--series-${n})`);

function draw(figure) {
  const graph = data.graphs[figure.id];
  const plot = figure.querySelector('.plot');
  const width = Math.round(plot.clientWidth);
  const height = Math.round(plot.clientHeight);
  if (!graph || !width || !height) return;
  const scaled = choice.scale;
  const lines = graph.l.map((line) => ({ name: line.n, points: points(graph, line, scaled) }));
  const all = lines.flatMap((line) => line.points);
  const now = figure.querySelector('.now');
  if (now && all.length) {
    now.querySelector('b').textContent = show(all.at(-1).measured, graph.s);
    const change = moved(graph);
    const words = now.querySelector('.moved');
    const size = Math.abs(change?.amount ?? 0).toFixed(0);
    const side = size === '0' || !graph.b || graph.b === 'neither' ? '' : change.amount < 0 === (graph.b === 'lower') ? 'good' : 'bad';
    words.className = `moved ${side}`;
    const amount = size === '0' ? 'no change' : `${change?.amount > 0 ? '+' : '−'}${size}${change?.unit}`;
    const where = change?.place ? ` on ${change.place}` : '';
    if (change?.unit) words.textContent = `${amount}${where} since ${change.since}${side ? `, ${side === 'good' ? 'better' : 'worse'}` : ''}`;
    else words.textContent = change ? `${change.why} since ${change.since}: too new to compare` : '';
  }
  const placed = all.some((point) => point.run[1] !== null);
  const remarks = [];
  if (placed && scaled && !(choice.unit && graph.d ? graph.g : graph.f)) remarks.push('Holds zeros or very small counts, so it stays as measured.');
  if (choice.unit && !graph.d && placed) remarks.push('Not a count of the whole game, so it is not divided.');
  if (choice.unit && graph.d) remarks.push('For 1,000 units alive.');
  figure.querySelector('.remark').textContent = remarks.join(' ');
  if (!all.length) {
    plot.replaceChildren(make('p', { class: 'quiet' }, 'Nothing measured in this period.'));
    return;
  }
  const values = all.map((point) => point.value);
  const [min, max] = [Math.min(...values), Math.max(...values)];
  const pad = (max - min) * 0.05;
  const ticks = steps(min >= 0 && min < max * 0.6 ? 0 : min - pad, max === min ? max + 1 : max);
  const [low, high] = [ticks[0], ticks.at(-1)];
  const sign = graph.u === '%' ? '%' : '';
  const brief = ticks.map((tick) => show(tick, graph.s).replace(/\.0+(?=\D|$)/, '') + sign);
  // Lines close together need all their digits to differ.
  const full = (tick) => (graph.s ? `${tick / 10}%` : tick.toLocaleString('en-GB', { maximumFractionDigits: 6 }) + sign);
  const labels = new Set(brief).size === ticks.length ? brief : ticks.map(full);
  const left = Math.max(...labels.map((label) => label.length)) * 6.4 + 8;
  const times = all.map((point) => point.run.time);
  const [start, end] = [Math.min(...times), Math.max(...times)];
  const x = (time) => (end === start ? (left + width) / 2 : left + 4 + ((time - start) / (end - start)) * (width - left - 12));
  const y = (value) => 14 + (1 - (value - low) / (high - low || 1)) * (height - 36);
  const svg = make('svg', { width, height, viewBox: `0 0 ${width} ${height}`, 'aria-hidden': 'true' });
  ticks.forEach((tick, index) => {
    svg.append(make('line', { class: 'grid', x1: left, x2: width, y1: y(tick), y2: y(tick) }));
    svg.append(make('text', { class: 'axis', x: left - 6, y: y(tick) + 4, 'text-anchor': 'end' }, labels[index]));
  });
  const marks = Math.max(2, Math.min(6, Math.floor((width - left) / 80)));
  let before = '';
  for (let i = 0; i < marks; i++) {
    const time = start + ((end - start) * i) / (marks - 1);
    const label = date(time);
    if (label !== before) svg.append(make('text', { class: 'axis', x: x(time), y: height - 4, 'text-anchor': i === 0 ? 'start' : i === marks - 1 ? 'end' : 'middle' }, label));
    before = label;
  }
  if (placed) {
    // Where the place, the size of the game or the way of counting changed: a
    // thin line and the new place's name. The newest is always named, an older one where it fits.
    const visits = [];
    for (const { run, visit } of lines[0].points) {
      const last = visits.at(-1);
      if (last?.visit === visit) continue;
      const name = data.places[run[1]] ?? '';
      const more = last?.place !== run[1] ? '' : graph.c && last.way !== run[6] ? ', counted anew' : run[3] ? `, ${show(run[3])} units` : '';
      visits.push({ visit, at: x(run.time), place: run[1], way: run[6], name: name + more });
    }
    let free = width;
    visits.reverse().forEach(({ at, name }, index) => {
      const long = name.length * 6 + 6;
      const from = index ? at + 3 : Math.max(0, Math.min(at + 3, width - long));
      if (index < visits.length - 1) svg.append(make('line', { class: 'move', x1: at, x2: at, y1: 14, y2: height - 22 }));
      if (name && from + long <= free) svg.append(make('text', { class: 'place', x: from, y: 10 }, name));
      free = Math.min(free, from + long <= free ? from : at);
    });
  }
  lines.forEach((line, index) => {
    const colour = COLOURS[index % COLOURS.length];
    const parts = [];
    for (const point of line.points) {
      if (parts.at(-1)?.[0].part !== point.part) parts.push([]);
      parts.at(-1).push(point);
    }
    for (const part of parts) {
      // Dots are the games; the line is the middle of each five, so one odd game does not bend it.
      const smooth = part.map((point, at) => [x(point.run.time), y(part.length < 8 ? point.value : median(part.slice(Math.max(0, at - 2), at + 3).map((p) => p.value)))]);
      if (part.length > 1) svg.append(make('path', { class: 'line', stroke: colour, d: `M${smooth.map((p) => p.map((n) => n.toFixed(1)).join(' ')).join('L')}` }));
      if (part.length === 1 || lines.length === 1)
        for (const point of part)
          svg.append(make('circle', { class: part.length === 1 ? 'one' : 'raw', fill: colour, cx: x(point.run.time).toFixed(1), cy: y(point.value).toFixed(1), r: part.length === 1 ? 3 : 1.8 }));
    }
    const end = line.points.at(-1);
    if (lines.length === 1 && end) svg.append(make('circle', { class: 'last', fill: colour, cx: x(end.run.time), cy: y(end.value), r: 4 }));
  });
  figure.querySelector('.series')?.replaceChildren(
    ...lines
      .filter((line) => line.points.length)
      .map((line) => {
        const swatch = make('i');
        swatch.style.background = COLOURS[lines.indexOf(line) % COLOURS.length];
        return make('li', {}, swatch, `${line.name} ${show(line.points.at(-1).value, graph.s)}${sign}`);
      }),
  );
  const cross = make('line', { class: 'cross', y1: 14, y2: height - 22, visibility: 'hidden' });
  const dot = make('circle', { class: 'last', r: 4, visibility: 'hidden' });
  svg.append(cross, dot);
  const tip = make('div', { class: 'tip', role: 'status', hidden: '' });
  plot.replaceChildren(svg, tip);

  const moments = [...new Set(times)].sort((a, b) => a - b);
  let at = moments.length;
  const pick = (index) => {
    at = Math.max(0, Math.min(moments.length - 1, index));
    const time = moments[at];
    const here = lines.map((line, i) => ({ line, i, point: line.points.find((p) => p.run.time === time) })).filter((h) => h.point);
    const { run } = here[0].point;
    const rows = here.map(({ line, point }) => {
      const value = `${show(point.value, graph.s)}${sign || (graph.u && lines.length === 1 ? ` ${graph.u}` : '')}`;
      return make('span', {}, make('b', {}, value), lines.length > 1 ? ` ${line.name}` : '');
    });
    if (scaled && here[0].point.value !== here[0].point.measured) rows.push(make('span', {}, `measured: ${show(here[0].point.measured, graph.s)}`));
    rows.push(make('span', {}, [date(time, !run[0].endsWith('T00:00:00Z')), data.places[run[1]]].filter(Boolean).join(', ')));
    if (run[4]) rows.push(make('span', {}, run[4]));
    const pull = data.pulls[run[2]];
    if (pull) rows.push(make('a', { href: `https://github.com/Anko59/AoeWorld/pull/${pull[0]}` }, `#${pull[0]} ${pull[1]}`));
    else if (run[2]) rows.push(make('span', {}, run[2]));
    tip.replaceChildren(...rows);
    tip.hidden = false;
    const px = x(time);
    tip.style.top = '0';
    tip.style.left = px < width / 2 ? `${px + 10}px` : 'auto';
    tip.style.right = px < width / 2 ? 'auto' : `${width - px + 10}px`;
    cross.setAttribute('x1', px);
    cross.setAttribute('x2', px);
    cross.setAttribute('visibility', 'visible');
    dot.setAttribute('cx', px);
    dot.setAttribute('cy', y(here[0].point.value));
    dot.setAttribute('fill', COLOURS[here[0].i % COLOURS.length]);
    dot.setAttribute('visibility', 'visible');
  };
  // A press keeps the words where they are, so that their link can be reached.
  let pinned = false;
  const hide = () => {
    pinned = false;
    tip.hidden = true;
    for (const mark of [cross, dot]) mark.setAttribute('visibility', 'hidden');
  };
  const near = (event) => {
    if (tip.contains(event.target) || (pinned && event.type === 'pointermove')) return;
    pinned = event.type === 'pointerdown';
    const px = event.clientX - svg.getBoundingClientRect().left;
    let best = 0;
    moments.forEach((time, index) => {
      if (Math.abs(x(time) - px) < Math.abs(x(moments[best]) - px)) best = index;
    });
    pick(best);
  };
  plot.onpointermove = near;
  plot.onpointerdown = near;
  plot.onpointerleave = (event) => event.pointerType === 'mouse' && !pinned && hide();
  const away = (event) => figure.contains(event.relatedTarget) || hide();
  figure.onblur = away;
  tip.addEventListener('focusout', away);
  // Pressing the link must not take the focus first: that would close the words.
  tip.onmousedown = (event) => event.preventDefault();
  figure.onkeydown = (event) => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (by) {
      event.preventDefault();
      pick(at + by);
    } else if (event.key === 'Escape') hide();
  };
}

const watch = new IntersectionObserver(
  (entries) => {
    for (const { target, isIntersecting } of entries) {
      if (!isIntersecting) seen.delete(target);
      else if (!seen.has(target)) {
        seen.add(target);
        draw(target);
      }
    }
  },
  { rootMargin: '300px' },
);
const redraw = () => seen.forEach(draw);

if (form) {
  try {
    Object.assign(choice, JSON.parse(localStorage.getItem('charts') ?? '{}'));
  } catch {
    // Storage may be closed to the page: the choice then lasts for this visit.
  }
  const period = form.querySelector(`[name="period"][value="${Number(choice.period)}"]`);
  if (period) period.checked = true;
  for (const name of ['scale', 'unit']) if (form.elements[name]) form.elements[name].checked = choice[name];
  if (!form.elements.scale) Object.assign(choice, { scale: false, unit: false });
  form.addEventListener('change', () => {
    choice.period = form.elements.period.value;
    let kept = {};
    if (form.elements.scale) {
      choice.scale = form.elements.scale.checked;
      choice.unit = form.elements.unit.checked;
    }
    try {
      kept = JSON.parse(localStorage.getItem('charts') ?? '{}');
      localStorage.setItem('charts', JSON.stringify(form.elements.scale ? choice : { ...kept, period: choice.period }));
    } catch {
      // As above.
    }
    redraw();
  });
}
document.querySelectorAll('.graph').forEach((figure) => watch.observe(figure));
let wide = innerWidth;
addEventListener('resize', () => {
  if (innerWidth !== wide) redraw();
  wide = innerWidth;
});

// A name to look for opens the themes that hold it.
const search = document.querySelector('input[type="search"]');
search?.addEventListener('input', () => {
  const word = search.value.trim().toLowerCase();
  for (const theme of document.querySelectorAll('.theme')) {
    let found = 0;
    for (const figure of theme.querySelectorAll('.graph, tbody tr')) {
      const fits = !word || figure.textContent.toLowerCase().includes(word);
      figure.hidden = !fits;
      if (fits) found++;
    }
    theme.hidden = !found;
    theme.open = Boolean(word) && found > 0;
  }
});
