// Game trends in chapters, each with its own address (`#/trends/units`). The first is the typical
// game of `results.json`; the others read `statistics.json`, fetched only when one is opened.
import { empty, h, SOURCE } from '../dom.js';
import { trendsView } from '../trends.js';
import { balance } from './balance.js';
import { civs } from './civs.js';
import { economy, managers } from './economy.js';
import { places } from './places.js';
import { survival } from './survival.js';
import { units } from './units.js';
import { war } from './war.js';
import { block, dated, sum } from './parts.js';

const CHAPTERS = [
  ['', 'Typical game'],
  ['civs', 'Civilisations', civs],
  ['units', 'Units and ships', units],
  ['survival', 'Who survives', survival],
  ['places', 'Start places', places],
  ['war', 'War', war],
  ['economy', 'Economy', economy],
  ['managers', 'Managers', managers],
  ['balance', 'Balance', balance],
];

let stats;
let due = 0;
let failed = false;
let since = 0;

// A failed load is tried again after a minute, not by the redraw that follows it; a loaded file is
// read again after ten.
function load(redraw) {
  if (Date.now() < due) return;
  due = Infinity;
  const next = (minutes) => { due = Date.now() + minutes * 60_000; };
  fetch(SOURCE.replace('results.json', 'statistics.json'), { cache: 'no-store' })
    .then((answer) => (answer.ok ? answer.json() : Promise.reject(new Error(answer.status))))
    .then((read) => { stats = read; failed = false; next(10); })
    .catch(() => { failed = true; next(1); })
    .finally(redraw);
}

export function chaptersView(context) {
  const { id, redraw } = context;
  const [, name, chapter] = CHAPTERS.find(([key]) => key === id) ?? CHAPTERS[0];
  const strip = h('nav', { class: 'trend-tabs', 'aria-label': 'Game trends' }, CHAPTERS.map(([key, title]) =>
    h('a', { href: `#/trends${key && `/${key}`}`, 'aria-current': title === name && 'page' }, title)));
  if (!chapter) {
    const typical = trendsView(context);
    return { title: typical.title, nodes: [strip, ...typical.nodes] };
  }
  const title = `${name} · Game trends`;
  load(redraw);
  if (!stats) return { title, nodes: [strip, empty(failed ? 'These figures could not be loaded.' : 'Loading the figures…')] };
  if (since >= stats.days.length) since = 0;
  // Days are chosen by the first one that counts; the balance is over all of them.
  const picker = !['balance', 'managers'].includes(id) && h('label', { class: 'since' }, 'Games since ',
    h('select', { onchange(e) { since = Number(e.target.value); redraw(); } },
      stats.days.map((day, i) => h('option', { value: i, selected: i === since }, i ? dated(day) : `${dated(day)} (all)`))));
  const days = stats.days.slice(since);
  const by = stats.by_day.slice(since);
  const view = { stats, since, days, by, redraw, total: (of) => sum(by, of) };
  // Days with only games continued from a save have nothing these chapters can average.
  const none = ['units', 'survival', 'war', 'economy'].includes(id) && !view.total((d) => d.games);
  const drawn = none ? block('No game from the start in these days') : chapter(view);
  return { title, nodes: [strip, picker, h('div', { class: 'charts' }, drawn)].filter(Boolean) };
}
