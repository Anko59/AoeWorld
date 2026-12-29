// Five-number summaries for full games only. Every row of a chart shares one scale.
import { compact, empty, h, micros, number, plural } from './dom.js';

const panels = {
  Play: [
    ['size.idle_villagers_permille', 'Idle villagers', percent],
    ['arrival.marches.arrived', 'Marches arrived'],
    ['arrival.marches.stopped', 'Marches stopped'],
    ['planning.stuck', 'Stuck routes'],
    ['planning.failed_search_work', 'Nodes searched on failed routes'],
    ['minutes', 'Game length', (n) => `${decimal(n)} min`],
  ],
  Growth: [
    ['size.units_produced', 'Units produced'],
    ['size.buildings_produced', 'Buildings made'],
    ['size.technologies_researched', 'Technologies'],
    ['size.ages_advanced', 'Ages advanced'],
    ['size.villagers', 'Villagers at the end'],
    ['size.completed_town_centers', 'Town centres at the end'],
  ],
  Battles: [
    ['counters.held_battles', 'Unwatched battles'],
    ['fights.hits', 'Hits'],
    ['fights.kills', 'Kills'],
    ['fights.losses', 'Losses'],
    ['counters.domains_captured', 'Town centres and castles taken'],
    ['arrival.marches.into_fight', 'Marches into battle'],
  ],
  Timing: [
    ['cost.tick_ms.p95', 'Tick · 95th percentile', (n) => `${n.toFixed(2)} ms`],
    ['cost.peak_memory_mib', 'Peak memory including observer', (n) => `${decimal(n)} MiB`],
    ['movement', 'Movement', micros], ['ai_seats', 'AI seats', micros],
    ['combat', 'Combat', micros], ['gathering', 'Gathering', micros],
    ['construction', 'Construction', micros], ['orders', 'Orders', micros],
    ['search', 'Search', micros], ['stewards', 'Stewards', micros],
  ],
};
panels.Reference = [
  ...panels.Play.slice(0, 3), ...panels.Growth.slice(0, 3), ...panels.Battles.slice(2, 4),
  ['ai_commands.total', 'Orders'],
];
const decimal = (n) => n.toLocaleString('en-GB', { maximumFractionDigits: 2 });
function percent(n) { return `${decimal(n / 10)}%`; }

let size, panel = 'Play', metric = '', limit = 6;
const engine = (v) => h('code', { title: v.engine }, v.engine.slice(0, 9));
const count = (n) => n >= 1000000 ? compact(n) : decimal(n);

function band(v, { n, q }, max, format) {
  const pos = (i) => 100 * q[i] / max;
  const span = (start, end) => `left:${pos(start)}%;width:${pos(end) - pos(start)}%`;
  const values = q.map(format);
  const title = ['Low', '25%', 'Median', '75%', 'High'].map((key, i) => `${key} ${values[i]}`).join(' · ');
  return h('li', { title: `${plural(n, 'game')} · ${title}` },
    engine(v),
    h('span', { class: 'spread', 'aria-label': title, role: 'img' },
      h('i', { style: span(0, 4) }), h('b', { style: span(1, 3) }),
      h('em', { style: `left:${pos(2)}%` })),
    h('strong', {}, values[2], n !== v.games && h('small', {}, ` (${number(n)})`)));
}

function chart(versions, field, [path, name, format = count]) {
  const rows = versions.filter((v) => v[field][path]);
  if (!rows.length) return null;
  const max = Math.max(...rows.map((v) => v[field][path].q[4])) || 1;
  return h('section', { class: 'distribution', title: path },
    h('h3', {}, name),
    h('ol', {}, rows.map((v) => band(v, v[field][path], max, format))),
    h('div', { class: 'scale' }, h('span', {}, format(0)), h('span', {}, format(max))));
}

export function trendsView({ trends, redraw }) {
  const title = 'Game trends';
  const all = trends?.versions ?? [];
  const note = h('p', { class: 'quiet' }, 'Changing AIs and shared runners affect these trends. Compare instructions on the same scene across two versions. Short stages and unwatched tests never rank.');
  if (!all.length) return { title, nodes: [empty('Waiting for the first measured league games.'), note] };
  const sizes = [...new Set(all.map((v) => v.size))].sort((a, b) => a - b);
  if (!sizes.includes(size)) size = all[0].size;
  const groups = all.filter((v) => v.size === size);
  const versions = groups.slice(0, limit);
  const field = panel === 'Reference' ? 'reference' : 'rows';
  const labels = Object.entries(trends.labels).filter(([path]) => versions.some((v) => v[field][path]));
  if (!labels.some(([path]) => path === metric)) metric = '';
  const measures = metric ? [[metric, trends.labels[metric]]] : panels[panel];
  const games = groups.reduce((sum, v) => sum + v.games, 0);
  return { title, nodes: [
    h('div', { class: 'trend-head' },
      h('div', { class: 'controls' },
        h('h2', {}, plural(games, 'ranked game')),
        h('select', { 'aria-label': 'Game size', onchange(e) { size = Number(e.target.value); limit = 6; redraw(); } },
          sizes.map((n) => h('option', { value: n, selected: n === size }, plural(n, 'realm')))),
        h('span', { class: 'quiet' }, plural(groups.length, 'engine version'))),
      h('ul', { class: 'versions' }, versions.map((v) =>
        h('li', {}, engine(v), ' · ', plural(v.games, 'game'), ' · ', plural(v.maps, 'map'))),
        limit < groups.length && h('li', {}, h('button', { onclick() { limit += 6; redraw(); } }, 'Older versions'))),
      note),
    h('div', { class: 'trends ' + field },
      h('div', { class: 'controls' },
        h('div', { class: 'panels' }, Object.keys(panels).map((name) =>
          h('button', { 'aria-pressed': name === panel ? 'true' : 'false',
            onclick() { panel = name; metric = ''; redraw(); } }, name))),
        h('select', { class: 'measure', 'aria-label': 'Individual benchmark row', onchange(e) { metric = e.target.value; redraw(); } },
          h('option', { value: '' }, 'Browse counters…'),
          labels.map(([key, label]) => h('option', { value: key, selected: metric === key }, label)))),
      h('div', { class: 'key' },
        h('span', { class: 'spread', 'aria-hidden': 'true' }, h('i'), h('b'), h('em')),
        'Range · middle half · median',
        field === 'reference' && h('strong', {}, 'One fixed AI seat per game'),
        panel === 'Timing' && !metric && h('span', {}, 'Phases per tick can overlap.')),
      h('div', { class: 'distributions' }, measures.map((m) => chart(versions, field, m)))),
  ] };
}
