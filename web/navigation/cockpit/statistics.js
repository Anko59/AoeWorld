import { bounds, clock, drawChart } from '/navigation/cockpit/history.js';
import { encounters, views } from '/navigation/cockpit/metrics.js';

const format = value => value == null ? 'Unavailable' : value.toLocaleString('en-US', { maximumFractionDigits: 4 });
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
const PAGE_SECONDS = 20 * 60;
const CLIENT_ROWS = 288;

export function initStatistics(body) {
  body.innerHTML = `<div class="far-row far-seg" aria-label="History view">${Object.keys(views).map(n =>
    `<button type="button" data-history-view="${n}">${n[0].toUpperCase() + n.slice(1)}</button>`).join('')}</div>
    <div class="far-row far-seg" aria-label="Time range">
      <button type="button" data-history-zoom="whole">Whole match</button>
      <button type="button" data-history-zoom="recent">Recent</button>
      <button type="button" data-history-zoom="beginning">Beginning</button>
    </div>
    <div class="far-row" data-history-pages hidden>
      <button class="far-chip" type="button" data-history-prev>Previous</button>
      <button class="far-chip" type="button" data-history-next>Next</button>
    </div>
    <label class="far-row" data-history-opponents hidden>Opponent <select class="far-input"><option value="">All encounters</option></select></label>
    <div class="far-row"><b data-history-range></b><label>Match cursor <input data-history-cursor type="range" min="0" max="0" value="0"></label></div>
    <p class="far-hint" data-history-status role="status"></p>
    <p class="far-hint" data-history-readings></p>
    <div data-history-charts></div>
    <div class="cockpit-army far-legend" aria-label="Living army by unit kind"></div>
    <p class="far-hint">Land held <b data-land>?</b>. <span data-land-coverage></span></p>`;

  const get = selector => body.querySelector(selector);
  const opponentSelect = get('select'), pointer = get('[data-history-cursor]');
  const charts = get('[data-history-charts]');
  const status = get('[data-history-status]');
  let active = false, controller, view = 'economy', zoom = 'whole', page = 0;
  let world, now = 0, hz = 20, rows = [], through, opponents = [], cursor;
  let plot = [], range = { from: 0, until: 0 };
  let opponent = '';

  function windowRange() {
    const span = PAGE_SECONDS * hz;
    if (zoom === 'beginning') return { from: page * span, until: Math.min(now, (page + 1) * span) };
    return { from: zoom === 'recent' ? Math.max(0, now - span) : 0, until: now };
  }

  function controls() {
    for (const button of body.querySelectorAll('[data-history-view]')) button.setAttribute('aria-pressed', String(button.dataset.historyView === view));
    for (const button of body.querySelectorAll('[data-history-zoom]')) button.setAttribute('aria-pressed', String(button.dataset.historyZoom === zoom));
    get('[data-history-pages]').hidden = zoom !== 'beginning' || now <= PAGE_SECONDS * hz;
    get('[data-history-prev]').disabled = page === 0;
    get('[data-history-next]').disabled = range.until >= now;
    get('[data-history-opponents]').hidden = view !== 'military';
    get('.cockpit-army').hidden = view !== 'military';
    const optionKeys = ['', ...opponents.map(([id, name]) => `${id}:${name}`)];
    if (opponentSelect.dataset.keys !== JSON.stringify(optionKeys)) {
      opponentSelect.replaceChildren(new Option('All encounters', ''), ...opponents.map(([id, name]) => new Option(name, id)));
      opponentSelect.dataset.keys = JSON.stringify(optionKeys);
    }
    opponentSelect.value = opponent;
  }

  function render() {
    range = { ...windowRange(), hz, gaps: [] };
    if (cursor != null && (cursor < range.from || cursor > range.until)) cursor = undefined;
    controls();
    get('[data-history-range]').textContent = `${clock(range.from, hz)} – ${clock(range.until, hz)}`;
    const displayThrough = rows.at(-1)?.tick ?? range.from;
    let previous = range.from;
    for (const row of rows) {
      if (row.start > previous) range.gaps.push([previous, row.start]);
      if (row.gap) range.gaps.push(row.gap);
      previous = row.tick;
    }
    if (displayThrough < range.until) range.gaps.push([displayThrough, range.until]);
    status.textContent = rows.length === 0 ? 'History unavailable for this interval.'
      : range.gaps.some(([, end]) => end < range.until) || (through != null && range.until - through > 5 * hz)
        ? 'Shaded areas mark gaps in the recorded history.' : '';

    const metrics = opponent && view === 'military' ? [encounters, ...views[view]] : views[view];
    if (plot.map(({ metric }) => metric.key).join() !== metrics.map(({ key }) => key).join()) {
      charts.innerHTML = metrics.map(({ key, title, hint, series }) =>
        `<div class="far-group">${title}</div>
        <div class="far-legend">${series.map(({ name, colour }) => `<span><i style="background:${colour}"></i>${name}</span>`).join('')}</div>
        <div class="far-history-plot"><canvas class="far-chart" data-chart="${key}" aria-label="${title} over time"></canvas><i hidden></i></div>
        <div class="far-hint" data-history-value></div>${hint ? `<p class="far-hint">${hint}</p>` : ''}`).join('');
      plot = metrics.map((metric, index) => ({
        metric, canvas: get(`[data-chart="${metric.key}"]`), output: charts.querySelectorAll('[data-history-value]')[index],
      }));
    }
    for (const chart of plot) {
      chart.series = chart.metric.series.map(series => ({
        ...series,
        points: pointsFor(rows, series.source, range.gaps),
      }));
      drawChart(chart.canvas, chart.series, range, chart.metric);
    }
    pointer.min = range.from; pointer.max = range.until;
    pointer.value = cursor ?? displayThrough;
    showCursor();
  }

  function showCursor() {
    const at = cursor ?? rows.at(-1)?.tick ?? range.from;
    const missing = cursor != null && range.gaps.some(([start, until]) => start < at && at < until);
    const reached = rows.filter(row => row.encounter && row.tick <= at).at(-1)?.encounter;
    get('[data-history-readings]').textContent = reached
      ? `${format(reached[0] + reached[1])} kills · ${format(reached[2] + reached[3])} losses · ${format(reached[5])} cargo losses` : '';
    for (const { canvas, output, series } of plot) {
      const marker = canvas.nextElementSibling;
      marker.hidden = cursor == null;
      const fraction = (at - range.from) / Math.max(1, range.until - range.from);
      marker.style.left = `${bounds.left + fraction * (canvas.clientWidth - bounds.left - bounds.right)}px`;
      output.textContent = `${clock(at, hz)} · ` + (missing ? 'Unavailable' : series.map(({ name, points }) => {
        const nearest = points.reduce((best, point) => !best || Math.abs(point[0] - at) <= Math.abs(best[0] - at) ? point : best, null);
        return `${name} ${format(nearest?.[1])}${nearest && nearest[0] !== at ? ` at ${clock(nearest[0], hz)}` : ''}`;
      }).join(' · '));
    }
  }

  async function subscribe(signal) {
    let initial = true, previousToken;
    while (!signal.aborted) {
      try {
        const token = localStorage.getItem('aoeworld.resume-token');
        if (previousToken != null && previousToken !== token) {
          world = undefined; rows = []; through = undefined; opponents = []; opponent = ''; initial = true;
          render();
        }
        previousToken = token;
        if (!token) { await pause(500); continue; }
        const query = new URLSearchParams({ view });
        if (world) query.set('world', world);
        if (opponent) query.set('opponent', opponent);
        if (zoom === 'beginning') {
          query.set('from', page * PAGE_SECONDS * hz);
          query.set('until', (page + 1) * PAGE_SECONDS * hz);
        }
        if (!initial && through != null) query.set('after', through);
        else if (zoom === 'recent') query.set('recent', PAGE_SECONDS);
        const response = await fetch(`/match/history?${query}`, { signal, headers: { 'X-AoeWorld-Controller-Token': token } });
        if (response.status === 409 || response.status === 401) {
          world = undefined; rows = []; through = undefined; opponents = []; opponent = ''; now = 0; initial = true;
          render();
          await pause(500);
          continue;
        }
        if (!response.ok) throw new Error('History is unavailable');
        const data = await response.json();
        if (signal.aborted) return;
        if (localStorage.getItem('aoeworld.resume-token') !== token) continue;
        const pageEnd = (page + 1) * PAGE_SECONDS * data.hz;
        const hasNextPage = zoom === 'beginning' && now <= pageEnd && data.now > pageEnd;
        const redraw = initial || data.rows.length || data.now - now >= 5 * hz || hasNextPage;
        ({ world, now, hz, opponents, available_through: through } = data);
        rows = initial ? data.rows : [...rows, ...data.rows];
        if (zoom === 'recent') rows = rows.filter(row => row.tick >= now - PAGE_SECONDS * hz);
        if (rows.length >= CLIENT_ROWS) { initial = true; continue; }
        if (redraw) render();
        if (zoom === 'beginning' && now > pageEnd && through >= pageEnd) return;
        initial = false;
        if (through == null || data.rows.length === 0) await pause(750);
      } catch (error) {
        if (signal.aborted) return;
        status.textContent = 'History temporarily unavailable.';
        await pause(1500);
      }
    }
  }

  function restart() {
    controller?.abort();
    rows = []; through = undefined; cursor = undefined;
    if (!active) return;
    render();
    status.textContent = 'Loading history…';
    controller = new AbortController();
    void subscribe(controller.signal);
  }

  body.querySelectorAll('[data-history-view]').forEach(button => button.onclick = () => {
    if (view === button.dataset.historyView) return;
    view = button.dataset.historyView; opponent = ''; restart();
  });
  body.querySelectorAll('[data-history-zoom]').forEach(button => button.onclick = () => {
    zoom = button.dataset.historyZoom; page = 0; restart();
  });
  get('[data-history-prev]').onclick = () => { page--; restart(); };
  get('[data-history-next]').onclick = () => { page++; restart(); };
  opponentSelect.onchange = () => { opponent = opponentSelect.value; restart(); };
  pointer.oninput = () => { cursor = Number(pointer.value); showCursor(); };
  charts.onpointermove = event => {
    if (!(event.target instanceof HTMLCanvasElement)) return;
    const width = event.target.clientWidth - bounds.left - bounds.right;
    const fraction = Math.max(0, Math.min(1, (event.offsetX - bounds.left) / Math.max(1, width)));
    cursor = Math.round(range.from + (range.until - range.from) * fraction);
    pointer.value = cursor; showCursor();
  };
  charts.onpointerleave = () => { cursor = undefined; showCursor(); };
  return {
    show(value) { if (value !== active) { active = value; restart(); } },
    reset() { world = undefined; now = 0; view = 'economy'; zoom = 'whole'; page = 0; opponent = ''; opponents = []; restart(); },
  };
}

function pointsFor(rows, source, gaps) {
  let previous;
  return rows.flatMap(row => (source(row) ?? []).map(([at, value]) => {
    const split = previous == null || gaps.some(([start, end]) => previous < end && start < at);
    previous = at;
    return [at, value, split];
  }));
}
