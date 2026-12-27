// The machine: whether the game keeps its pace, what a tick is spent on, and
// what the server, the computer players and the page need.
import { arms } from '../arms.js';
import { areaChart } from '../charts/areas.js';
import { gridLines, unrecorded } from '../charts/lines.js';
import { ceiling, clock, h, marks, nothing, panel, plot, s, short, whole } from '../dom.js';

const PHASES = [['movement', 'Movement', '#2f6596'], ['planning', 'Routes', '#5f93bd'], ['steward_economy', 'Stewards', '#7d5a33'], ['combat', 'Combat', '#a8322a'], ['gathering', 'Gathering', '#c78a12'], ['construction', 'Building', '#8f7d4a'], ['spacing', 'Spacing', '#6f8f5a'], ['orders', 'Orders', '#7b4a9c']];

/** One measure by the minute, over the whole match so that all drawings line up. */
function minuteLine(match, rows, at, { width, height, max, format = short, lines, target }) {
  const left = 50, right = width - 14, top = 10, bottom = height - 22;
  const top_ = max ?? ceiling(Math.max(...rows.flatMap(row => lines.map(line => line.value(row) ?? 0))));
  const until = match.last * match.minutes;
  const x = minute => left + ((right - left) * minute) / until, y = value => bottom - ((bottom - top) * Math.min(value, top_)) / top_;
  const from = rows[0].t;
  return s('svg', { width, height, class: 'chart' }, gridLines({ y, max: top_, left, right, format }),
    unrecorded(left, x(from), top, bottom),
    target && [s('line', { x1: left, x2: right, y1: y(target), y2: y(target), class: 'mean' })],
    marks(until).map(t => s('text', { x: x(t), y: bottom + 15, 'text-anchor': t ? 'middle' : 'start', class: 'tick' }, clock(t))),
    lines.map(line => s('path', { d: rows.map((row, i) => { const value = line.value(row); return value == null ? '' : `${i && line.value(rows[i - 1]) != null ? 'L' : 'M'}${x(Math.min(row.t, until)).toFixed(1)} ${y(value).toFixed(1)}`; }).join(''), class: 'line', stroke: line.colour })),
    lines.length > 1 && lines.map((line, i) => [s('rect', { x: left + 12 + lines.slice(0, i).reduce((wide, { name }) => wide + name.length * 7.4 + 34, 0), y: top + 2, width: 10, height: 10, fill: line.colour }), s('text', { x: left + 27 + lines.slice(0, i).reduce((wide, { name }) => wide + name.length * 7.4 + 34, 0), y: top + 11, class: 'name halo' }, line.name)]),
    s('line', { x1: x(at * match.minutes), x2: x(at * match.minutes), y1: top, y2: bottom, class: 'now' }));
}

/** The rows laid on the match's own steps, the dearest of each step; a rare peak goes beyond the drawing and is told. */
function phases(match, rows, at, width, height) {
  const names = match.phaseNames;
  const part = (row, key) => row.ph[names.indexOf(key)];
  const steps = Array.from({ length: match.last + 1 }, () => null);
  for (const row of rows) {
    const step = Math.min(match.last, Math.round(row.t / match.minutes));
    if (row.tps && (!steps[step] || part(steps[step], 'total') < part(row, 'total'))) steps[step] = row;
  }
  // Of a short match a step is less than the minute that is measured: the last reading holds until the next.
  const from = steps.findIndex(row => row);
  if (from < 0) return nothing('Not measured in this match.');
  for (let step = from + 1; step < steps.length; step += 1) steps[step] ??= steps[step - 1];
  const layers = PHASES.map(([key, name, colour]) => ({ name, colour, values: steps.map(row => (row ? part(row, key) : 0)) }));
  layers.push({ name: 'All the rest', colour: '#b9a988', values: steps.map(row => (row ? Math.max(0, part(row, 'total') - PHASES.reduce((all, [key]) => all + part(row, key), 0)) : 0)) });
  const totals = steps.slice(from).map(row => part(row, 'total')).sort((x, y) => x - y);
  return areaChart(layers, { width, height, minutes: match.minutes, at, max: ceiling(totals[Math.floor(totals.length * 0.97)] * 1.05), format: ms, from, label: 104 });
}

/** Milliseconds, with as many digits as a small one needs. */
const ms = value => `${value >= 10 ? whole(value) : +value.toFixed(value < 1 ? 2 : 1)} ms`;
const GB = 2 ** 30;
const gigabytes = value => `${value.toFixed(1)} GB`;

/** The stores the server counts itself, where the whole memory was not recorded. */
function stores(match) {
  const parts = [['Snapshots for the page', match.snapshots.live_bytes], ['Ground kept ready', match.terrain.resident_bytes], ['Ways between places', match.memory.portal_cache.retained_bytes], ['Trees, mines and herds', match.memory.resource_cache.retained_bytes]];
  const most = Math.max(...parts.map(([, bytes]) => bytes));
  return h('div', { class: 'memory' }, parts.map(([name, bytes]) => h('div', {}, h('span', {}, name), h('i', { style: `width:${(56 * bytes) / most}%` }), h('b', {}, `${whole(bytes / 2 ** 20)} MB`))),
    h('p', {}, 'These are the stores the server counts itself. The whole memory of the server, the computer players and the page through time was not recorded in this match; it is recorded from the next one on.'));
}

/** Whose armies walk in vain: turned back, stuck or idle, and what their routes cost. */
function waste(match, count) {
  const worst = match.realms.filter(realm => realm.waste).sort((a, b) => b.waste.route_work - a.waste.route_work).slice(0, count);
  if (!worst.length) return nothing('Not measured in this match.');
  const most = Math.max(1, worst[0].waste.route_work);
  return h('table', { class: 'ledger' }, h('thead', {}, h('tr', {}, ['Realm', 'Route work', 'Turned', 'Stuck'].map((name, i) => h('th', { class: i > 1 && 'number' }, name)))),
    h('tbody', {}, worst.map(realm => h('tr', {}, h('td', {}, h('span', { class: 'who' }, arms(realm, 16), realm.name)),
      h('td', { class: 'bar' }, h('i', { style: `width:${(50 * realm.waste.route_work) / most}%;background:${realm.colour}` }), h('span', {}, short(realm.waste.route_work))),
      ['march_reversals', 'stuck_unit_minutes'].map(name => h('td', { class: 'number' }, realm.waste[name].toFixed(1)))))));
}

/** Whether the game kept its pace, in words: nothing is claimed that was not measured. */
function keeping(rows, now) {
  const slow = row => row.tps < 9.5, first = rows[0];
  // Behind for ten minutes on end: one slow minute, as after a load, is not falling behind.
  const late = rows.find((_, i) => i + 10 <= rows.length && rows.slice(i, i + 10).every(slow));
  if (late && late === first) return ['10 is full speed, never reached for long', `${short(late.units)} at the first reading`];
  if (late) return [`10 is full speed, held until ${clock(late.t)}`, `${short(late.units)} when it fell behind`];
  if (slow(now)) return ['10 is full speed', 'the game is behind now'];
  if (rows.length < 10) return ['10 is full speed', 'the game keeps its pace'];
  const when = first.t > 2 ? `since ${clock(first.t)}` : 'all the time';
  return [`10 is full speed, held ${rows.some(slow) ? 'nearly ' : ''}${when}`, rows.some(slow) ? 'only short delays' : 'never fell behind'];
}

export function machineView(match, { at }) {
  if (!match.server?.length) return h('div', { class: 'view machine unmeasured' }, h('section', { class: 'panel' }, nothing('The machine is measured once a minute. The first minute has not been told yet.')));
  const minute = at * match.minutes, until = match.last * match.minutes;
  const rows = match.server.filter(row => row.t <= until + 0.5), pages = match.client.filter(row => row.t <= until + 0.5);
  const then = list => list.findLast(row => row.t <= minute) ?? list[0];
  const now = then(rows.filter(row => row.tps).length ? rows.filter(row => row.tps) : rows), page = then(pages);
  const [pace, load] = keeping(rows.filter(row => row.tps), now);
  const processors = rows.findLast(row => row.processor)?.processor, measured = rows.some(row => row.memory);
  const figure = (value, label, note) => h('div', { class: 'figure' }, h('b', {}, value), h('span', {}, label), h('small', {}, note));
  const chart = (list, options) => plot((width, height) => minuteLine(match, list, at, { width, height, ...options }));
  return h('div', { class: measured ? 'view machine measured' : 'view machine' },
    h('div', { class: 'figures' },
      figure(now.tps.toFixed(1), 'ticks a second', pace), figure(ms(now.ph[match.phaseNames.indexOf('total')]), 'for one tick', '100 ms is the limit'),
      figure(short(now.units), 'units', load), figure(`${(now.ai / 60000).toFixed(1)}`, 'processors for the computer players', `${match.realms.filter(realm => !realm.you).length} of them`), now.memory ? figure(gigabytes(now.memory.process / GB), 'memory of the server', `${gigabytes(now.memory.free / GB)} are free on the machine`) : figure(page ? `${whole(page.f[0])} ms` : '–', 'for one picture of your page', page ? `the slowest took ${whole(page.f[2])} ms` : 'no page has reported')),
    panel('The pace of the game', 'ticks a second, 10 at full speed', chart(rows.map(row => (row.tps ? row : { ...row, tps: null })), { max: 12, target: 10, lines: [{ value: row => row.tps, colour: '#2f6596' }] })),
    panel('Units in the world', 'the load on the machine', chart(rows, { lines: [{ value: row => row.units, colour: '#6b4a2a' }] })),
    processors
      ? panel('Processors in use', `of ${processors.cores}`, chart(rows, { format: value => value.toFixed(1), lines: [{ name: 'the machine', value: row => row.processor?.machine, colour: '#8f7d4a' }, { name: 'the server', value: row => row.processor?.process, colour: '#2f6596' }, { name: 'its players', value: row => row.ai / 60000, colour: '#7b4a9c' }] }))
      : panel('Thinking of the computer players', 'processors in use', chart(rows, { format: value => value.toFixed(2), lines: [{ value: row => row.ai / 60000, colour: '#7b4a9c' }] })),
    measured && panel('Memory', 'gigabytes', chart(rows, { format: value => value.toFixed(1), lines: [{ name: 'the server', value: row => row.memory && (row.memory.process + row.memory.process_swap) / GB, colour: '#a8322a' }, { name: 'free', value: row => row.memory && row.memory.free / GB, colour: '#4f7f1f' }] })),
    panel('What a tick is spent on', 'milliseconds; 100 is the limit for full speed', plot((width, height) => phases(match, rows, at, width, height))),
    panel('Your page', 'milliseconds for one picture', !pages.length ? nothing('No page has reported yet.') : chart(pages, { max: 600, lines: [{ name: 'usual', value: row => row.f[0], colour: '#2f7d6b' }, { name: 'one in twenty', value: row => row.f[1], colour: '#c78a12' }] })),
    measured || !match.snapshots ? panel('Marches in vain', 'each minute, all realms', waste(match, 7)) : panel('Memory of the server', 'at the last reading', stores(match)));
}
