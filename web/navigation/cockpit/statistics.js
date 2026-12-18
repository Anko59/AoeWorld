import { averageRates, clock, drawChart, historyPoints } from '/navigation/cockpit/history.js';
import { encounters, views } from '/navigation/cockpit/metrics.js';
import { dragToZoom, minZoomTicks } from '/navigation/cockpit/zoom.js';

const format = value => value == null ? 'Unavailable' : value.toLocaleString('en-US', { maximumFractionDigits: 4 });
const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
const WINDOW_MINUTES = [2, 5, 10, 20, 60];
const MAX_RECENT_MINUTES = 20;
const CLIENT_ROWS = 288;

export function initStatistics(body) {
  body.innerHTML = `<div class="far-row far-seg" aria-label="History view">${Object.keys(views).map(n =>
    `<button type="button" data-history-view="${n}">${n[0].toUpperCase() + n.slice(1)}</button>`).join('')}</div>
    <div class="far-row far-history-tools">
      <label>Window size <select class="far-input" data-history-window>${WINDOW_MINUTES.map(minutes =>
        `<option value="${minutes}">Last ${minutes} minutes</option>`).join('')}
        <option value="all" selected>All time</option></select></label>
      <button class="far-chip" type="button" data-history-zoom-in title="Drag across a graph to zoom into a specific interval">Zoom in</button>
      <button class="far-chip" type="button" data-history-reset>Reset zoom</button>
      <b data-history-range></b>
    </div>
    <label class="far-row" data-history-opponents hidden>Opponent <select class="far-input"><option value="">All encounters</option></select></label>
    <p class="far-hint" data-history-status role="status"></p>
    <p class="far-hint" data-history-readings></p>
    <div data-history-charts></div>
    <div class="cockpit-army far-legend" aria-label="Living army by unit kind"></div>
    <p class="far-hint">Land held <b data-land>?</b>. <span data-land-coverage></span></p>`;

  const get = selector => body.querySelector(selector);
  const opponentSelect = get('[data-history-opponents] select'), windowSelect = get('[data-history-window]');
  const charts = get('[data-history-charts]');
  const status = get('[data-history-status]');
  const zoomIn = get('[data-history-zoom-in]'), resetZoom = get('[data-history-reset]');
  let active = false, controller, view = 'economy', zoom;
  let world, now = 0, hz = 20, rows = [], through, opponents = [];
  let plot = [], range = { from: 0, until: 0, gaps: [] };
  let opponent = '';

  const windowStart = () => Math.max(0, now - Number(windowSelect.value) * 60 * hz);

  function controls() {
    for (const button of body.querySelectorAll('[data-history-view]')) button.setAttribute('aria-pressed', String(button.dataset.historyView === view));
    zoomIn.disabled = range.until - range.from <= minZoomTicks(hz);
    resetZoom.disabled = !zoom;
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
    range = { ...(zoom ?? { from: windowSelect.value === 'all' ? 0 : windowStart(), until: now }), hz, gaps: [] };
    controls();
    get('[data-history-range]').textContent = `${clock(range.from, hz)} – ${clock(range.until, hz)}`;
    const visible = averageRates(rows, hz).filter(row => row.tick >= range.from && row.tick <= range.until);
    let previous = range.from;
    const markGap = (start, end) => {
      start = Math.max(start, range.from);
      end = Math.min(end, range.until);
      if (start < end) range.gaps.push([start, end]);
    };
    for (const row of visible) {
      markGap(previous, row.start);
      if (row.gap) markGap(...row.gap);
      previous = row.tick;
    }
    markGap(previous, range.until);
    status.textContent = visible.length === 0 ? 'History unavailable for this interval.'
      : range.gaps.some(([, end]) => end < range.until) || range.until - previous > 5 * hz
        ? 'Shaded areas mark gaps in the recorded history.' : '';

    const reached = visible.at(-1)?.encounter;
    get('[data-history-readings]').textContent = reached
      ? `${format(reached[0] + reached[1])} kills · ${format(reached[2] + reached[3])} losses · ${format(reached[5])} cargo losses` : '';

    const metrics = opponent && view === 'military' ? [encounters, ...views[view]] : views[view];
    if (plot.map(({ metric }) => metric.key).join() !== metrics.map(({ key }) => key).join()) {
      charts.innerHTML = metrics.map(({ key, title, hint, series }) =>
        `<div class="far-group">${title}</div>
        <div class="far-legend">${series.map(({ name, colour }) => `<span><i style="background:${colour}"></i>${name}</span>`).join('')}</div>
        <div class="far-history-plot"><canvas class="far-chart" data-chart="${key}" aria-label="${title} over time"></canvas><span hidden></span></div>
        <div class="far-hint" data-history-value></div>${hint ? `<p class="far-hint">${hint}</p>` : ''}`).join('');
      plot = metrics.map((metric, index) => {
        const canvas = get(`[data-chart="${metric.key}"]`);
        dragToZoom(canvas, () => range, applyZoom);
        return { metric, canvas, output: charts.querySelectorAll('[data-history-value]')[index] };
      });
    }
    for (const chart of plot) {
      chart.series = chart.metric.series.map(series => ({
        ...series,
        points: historyPoints(visible, series.source, range, !chart.metric.cumulative && !chart.metric.averaged),
      }));
      chart.output.textContent = visible.length ? `${clock(previous, hz)} · ` + chart.series.map(({ name, points }) =>
        `${name} ${format(points.at(-1)?.[1])}`).join(' · ') : '';
    }
    draw();
  }

  function draw() {
    for (const chart of plot) drawChart(chart.canvas, chart.series, range, chart.metric);
  }
  new ResizeObserver(() => { if (active) draw(); }).observe(charts);

  function applyZoom(from, until) {
    if (until - from < minZoomTicks(hz) || (from === range.from && until === range.until)) return;
    zoom = { from, until };
    restart();
  }

  function forgetMatch() {
    world = undefined; now = 0; rows = []; through = undefined;
    opponents = []; opponent = ''; zoom = undefined;
  }

  async function subscribe(signal) {
    let initial = true, needsAnchor = true, previousToken;
    while (!signal.aborted) {
      try {
        const token = localStorage.getItem('aoeworld.resume-token');
        if (previousToken && previousToken !== token) {
          forgetMatch(); initial = true; needsAnchor = true;
          render();
        }
        previousToken = token;
        if (!token) { await pause(500); continue; }
        const minutes = Number(windowSelect.value);
        // Relative requests are capped at 20 minutes. Read the current
        // server clock before choosing an absolute start for a longer window.
        const anchor = initial && !zoom && needsAnchor && minutes > MAX_RECENT_MINUTES;
        const query = new URLSearchParams({ view });
        if (world) query.set('world', world);
        if (opponent) query.set('opponent', opponent);
        if (zoom) {
          query.set('from', zoom.from);
          query.set('until', zoom.until);
        } else if (!initial && through != null) {
          query.set('after', through);
        } else if (anchor) {
          query.set('recent', 0);
        } else if (minutes > MAX_RECENT_MINUTES) {
          query.set('from', windowStart());
        } else if (minutes) {
          query.set('recent', minutes * 60);
        }
        const response = await fetch(`/match/history?${query}`, { signal, headers: { 'X-AoeWorld-Controller-Token': token } });
        if (response.status === 409 || response.status === 401) {
          if (signal.aborted) return;
          forgetMatch(); initial = true; needsAnchor = true;
          render();
          await pause(500);
          continue;
        }
        if (!response.ok) throw new Error('History is unavailable');
        const data = await response.json();
        if (signal.aborted) return;
        if (localStorage.getItem('aoeworld.resume-token') !== token) continue;
        ({ world, now, hz, opponents, available_through: through } = data);
        if (anchor) {
          needsAnchor = false;
          continue;
        }
        rows = initial ? data.rows : [...rows, ...data.rows];
        if (!zoom && windowSelect.value !== 'all') rows = rows.filter(row => row.tick >= windowStart());
        if (initial || data.rows.length || (!zoom && now - range.until >= 5 * hz)) render();
        if (zoom) return;
        initial = rows.length >= CLIENT_ROWS;
        if (!data.rows.length || through == null) await pause(750);
      } catch (error) {
        if (signal.aborted) return;
        status.textContent = 'History temporarily unavailable.';
        await pause(1500);
      }
    }
  }

  function restart() {
    controller?.abort();
    rows = []; through = undefined;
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
  const clearZoom = () => { zoom = undefined; restart(); };
  windowSelect.onchange = clearZoom;
  resetZoom.onclick = clearZoom;
  zoomIn.onclick = () => {
    const span = range.until - range.from;
    const trim = Math.min(Math.floor(span / 2), span - minZoomTicks(hz));
    applyZoom(range.from + Math.floor(trim / 2), range.until - Math.ceil(trim / 2));
  };
  opponentSelect.onchange = () => { opponent = opponentSelect.value; restart(); };
  return {
    show(value) { if (value !== active) { active = value; restart(); } },
    reset() { forgetMatch(); view = 'economy'; windowSelect.value = 'all'; restart(); },
  };
}
