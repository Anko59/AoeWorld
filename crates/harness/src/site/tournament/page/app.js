// The page of the AI tournament (docs/site.md). It reads one file,
// `results.json`, which the machine that plays the games keeps fresh on the
// `ai-results` branch, and draws the view the address names.
import { ago, empty, h, plural, seconds, SOURCE } from './dom.js';
import { finalView, runningFinal } from './final.js';
import { gamesView } from './games.js';
import { agentsView, familiesView } from './groups.js';
import { profileView } from './profile.js';
import { ranked, rankingView } from './ranking.js';
import { setFamilies } from './shields.js';
import { chaptersView } from './trends/chapters.js';
import { workshopView } from './workshop.js';

const REFRESH_MS = 2 * 60 * 1000;
/** The publisher writes at least every 20 minutes: past this it has stopped. */
const SILENT_S = 45 * 60;

const TABS = [
  ['', 'Ranking'],
  ['workshop', 'Workshop'],
  ['families', 'Families'],
  ['agents', 'Coding agents'],
  ['finals', 'Finals'],
  ['games', 'Games'],
  ['trends', 'Game trends'],
];
const LISTS = { mutators: [], running: [], waiting: [], postponed: [], costs: [], limits: [], settings: [] };
function finals(data) {
  const nodes = [runningFinal(data), ...data.finals.map((final, i) => finalView(final, data, i === 0 ? ranked(data).slice(0, 3) : []))].filter(Boolean);
  return { title: 'Finals', nodes: nodes.length ? nodes : [empty('No finals yet.')] };
}

const VIEWS = { finals, '': rankingView, workshop: workshopView, families: familiesView, agents: agentsView, games: gamesView, trends: chaptersView, ai: profileView };

const view = document.getElementById('view');
let data = null;
let text = '';
let failed = false;

function route() {
  const [name = '', id = ''] = location.hash.replace(/^#\/?/, '').split('/');
  // Ids need no escapes; a broken link is an unknown AI, never an error.
  return { name: Object.hasOwn(VIEWS, name) ? name : '', id };
}

const STATES = { running: 'Running', paused: 'Paused', stopped: 'Stopped' };

function live() {
  if (!data) return [];
  const { status } = data;
  const silent = Date.now() / 1000 - (seconds(data.published) ?? 0) > SILENT_S;
  const state = silent ? 'silent' : (status.state ?? '');
  return [
    h('span', { class: `state ${state}` }, silent ? 'No news' : (STATES[state] ?? 'Not started')),
    data.round ? h('span', {}, `Round ${data.round}`) : null,
    status.now && !silent ? h('span', {}, status.now) : null,
    !silent && status.games_per_hour ? h('span', {}, `${plural(Math.round(status.games_per_hour), 'game')} an hour`) : null,
    !silent && status.authors_running
      ? h('span', {}, `${plural(status.authors_running, 'coding agent')} writing now`)
      : null,
    h('span', { class: 'quiet' }, `Updated ${ago(data.published)}`),
    silent && h('span', { class: 'quiet' }, 'The machine that plays the games has stopped sending results.'),
    failed && h('span', { class: 'quiet' }, 'The latest check failed; trying again soon.'),
  ].filter(Boolean);
}

function tabs(current) {
  return TABS.map(([name, title]) =>
    h('a', { href: `#/${name}`, 'aria-current': name === current && 'page' }, title),
  );
}

function draw() {
  document.getElementById('live').replaceChildren(...live());
  const { name, id } = route();
  const strip = document.getElementById('tabs');
  strip.replaceChildren(...tabs(name));
  // On a phone the open tab may stand past the edge.
  const open = strip.querySelector('[aria-current]');
  if (open) strip.scrollLeft += open.getBoundingClientRect().left - strip.getBoundingClientRect().left;
  if (!data) {
    if (failed)
      view.replaceChildren(empty('The results could not be loaded. This page tries again every two minutes.'));
    return;
  }
  setFamilies(data.families);
  const byId = new Map(data.ais.map((ai) => [ai.id, ai]));
  const { title, nodes } = VIEWS[name]({ ...data, byId, id, redraw: draw });
  document.title = `${title} · AoeWorld`;
  view.replaceChildren(...nodes);
}

async function load() {
  try {
    const answer = await fetch(SOURCE, { cache: 'no-store' });
    if (!answer.ok) throw new Error(`${answer.status}`);
    const next = await answer.text();
    failed = false;
    if (next !== text) {
      data = JSON.parse(next);
      // The page and the publisher are updated apart: a list the file lacks is an empty one.
      data.status = { ...LISTS, ...data.status };
      data.finals ??= [];
      data.best_of_level ??= [];
      data.best_of_load ??= [];
      text = next;
      // A film being watched is not torn down by news: the next change of view shows it.
      const watching = [...document.querySelectorAll('video')].some((video) => !video.paused);
      if (!watching) return draw();
    }
  } catch {
    failed = true;
    if (!data) return draw();
  }
  document.getElementById('live').replaceChildren(...live());
}

addEventListener('hashchange', () => {
  draw();
  scrollTo(0, 0);
});
document.addEventListener('visibilitychange', () => {
  if (!document.hidden) load();
});
setInterval(() => {
  if (!document.hidden) load();
}, REFRESH_MS);
draw();
load();
