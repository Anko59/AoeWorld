// Small helpers: elements, numbers, times. Text always goes in as text nodes:
// names and ideas are written by coding agents.

const LOCAL = ['localhost', '127.0.0.1'].includes(location.hostname);
/** Where the results of the tournament are. */
export const SOURCE = LOCAL
  ? 'results.json'
  : 'https://raw.githubusercontent.com/Anko59/AoeWorld/ai-results/results.json';

const SVG = 'http://www.w3.org/2000/svg';

function fill(node, attributes, children) {
  for (const [name, value] of Object.entries(attributes ?? {})) {
    if (value === undefined || value === null || value === false) continue;
    if (name.startsWith('on')) node.addEventListener(name.slice(2), value);
    else node.setAttribute(name, value === true ? '' : String(value));
  }
  for (const child of children.flat(Infinity)) {
    if (child === undefined || child === null || child === false) continue;
    node.append(child instanceof Node ? child : String(child));
  }
  return node;
}

export const h = (tag, attributes, ...children) =>
  fill(document.createElement(tag), attributes, children);

export const s = (tag, attributes, ...children) =>
  fill(document.createElementNS(SVG, tag), attributes, children);

export const known = (value) => value !== undefined && value !== null && Number.isFinite(value);

const NONE = '–';
const whole = new Intl.NumberFormat('en-GB', { maximumFractionDigits: 0 });
const short = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 });

export const number = (value) => (known(value) ? whole.format(value) : NONE);
export const compact = (value) => (known(value) ? short.format(value) : NONE);
export const signed = (value) => {
  if (!known(value)) return NONE;
  const text = whole.format(Math.abs(value));
  if (text === '0') return '0';
  return `${value > 0 ? '+' : '−'}${text}`;
};
export const share = (part, all) => (all > 0 ? `${Math.round((100 * part) / all)}%` : NONE);
export const micros = (value) => {
  if (!known(value)) return NONE;
  return value >= 1000 ? `${(value / 1000).toFixed(1)} ms` : `${whole.format(value)} µs`;
};
export const dollars = (value) => {
  if (!known(value)) return NONE;
  return value > 0 && value < 0.01 ? 'under $0.01' : `$${value.toFixed(2)}`;
};
export const times = (value) => `${value.toFixed(2)}×`;
/** Work on the server against today's AI, whole and for each unit. */
export const load = (ai) => {
  if (!known(ai.server_load)) return 'not measured yet';
  return `${times(ai.server_load)}${known(ai.server_load_per_unit) ? `, ${times(ai.server_load_per_unit)} per unit` : ''}`;
};
export const plural = (count, one, many = `${one}s`) => `${number(count)} ${count === 1 ? one : many}`;

/** The AI the game ships with. The tournament has other built-in ones, such as its example. */
export const isGameAi = (ai) => ai.id === 'reference';

/** Nineteen times in twenty the true rating is within this much. */
export const margin = (ai) => 1.96 * (ai.error ?? 0);

/** The lower end of that range: a new AI with one lucky game does not lead by it. */
export const sure = (ai) => ai.rating - margin(ai);

/** Whether any row has a figure for `key`: one that nobody has is not shown at all. */
export const anyone = (rows, key) => rows.some((row) => known(row[key]));

export const seconds = (iso) => {
  const at = Date.parse(iso ?? '');
  return Number.isFinite(at) ? at / 1000 : null;
};

export function ago(iso) {
  const at = seconds(iso);
  if (at === null) return 'at an unknown time';
  const minutes = Math.round((Date.now() / 1000 - at) / 60);
  if (minutes < 1) return 'just now';
  if (minutes < 60) return `${minutes} min ago`;
  if (minutes < 48 * 60) return `${Math.round(minutes / 60)} h ago`;
  return `${Math.round(minutes / 1440)} days ago`;
}

export function when(epoch) {
  if (!known(epoch)) return NONE;
  return new Date(epoch * 1000).toLocaleString('en-GB', {
    day: 'numeric',
    month: 'short',
    hour: '2-digit',
    minute: '2-digit',
  });
}

export const section = (title, note, ...children) =>
  h('section', {}, h('h2', {}, title), note && h('p', { class: 'note' }, note), ...children);

/** What an AI's fitness in one game is; the league's own time of the change decides which rule holds. */
export const fitness = (data) =>
  data.status.regraded
    ? 'The last realm standing has 1. Every other realm has the root of its share of all strength at the end, or half of that root’s average over the whole game, whichever is more. So a realm that fell counts by how strong it was and for how long, and falling never pays.'
    : 'Fitness is the root of a realm’s share of all realms’ strength at the end.';

export const empty = (text) => h('p', { class: 'empty' }, text);

/**
 * A table. `columns`: `{ title, cell(row), n?, note? }`; on a phone each row
 * becomes a block and `title` stands before its value.
 */
export function table(columns, rows, className = '') {
  return h(
    'table',
    { class: className },
    h(
      'thead',
      {},
      h(
        'tr',
        {},
        columns.map((c) => h('th', { class: c.n && 'n', title: c.note, scope: 'col' }, c.title)),
      ),
    ),
    h(
      'tbody',
      {},
      rows.map((row) =>
        h(
          'tr',
          {},
          columns.map((c) =>
            h('td', { class: [c.n && 'n', c.as].filter(Boolean).join(' '), 'data-title': c.title }, c.cell(row)),
          ),
        ),
      ),
    ),
  );
}
