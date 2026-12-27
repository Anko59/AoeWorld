// The overseer's page: five views of one match, and one moment for all of them.
import { h, sum, whole } from './dom.js';
import { readMatch } from './match.js';
import { timeline } from './timeline.js';
import { economyView } from './views/economy.js';
import { machineView } from './views/machine.js';
import { ashore, provinceNames } from './views/map.js';
import { realmsView } from './views/realms.js';
import { warView } from './views/war.js';
import { worldView } from './views/world.js';

const VIEWS = [['world', 'World', worldView], ['war', 'War', warView], ['economy', 'Economy', economyView], ['realms', 'Realms', realmsView], ['machine', 'Machine', machineView]];

const compared = 4;

/**
 * Draws the panel into `root`; `update(data)` gives it a match and later a newer one.
 * `ground` holds the picture of the ground and the province numbers, `go` shows a
 * place of the live world, and `opened` hears which view is looked at.
 */
export function start(root, { ground, go, map, opened = () => {} }) {
  const state = { view: 'world', at: 0, lens: 'land', picked: null, measure: 'tiles', running: false, pinned: null };
  /** The page is drawn for 1920 by 1080; a larger screen gets larger text, not emptier panels. */
  const zoom = () => Math.max(.65, Math.min(innerWidth / 1920, innerHeight / 1080));
  const fit = () => root.style.setProperty('--zoom', zoom());
  const main = h('main', {}), bottom = h('div', {}), ways = VIEWS.map(([key, name]) => h('button', { type: 'button', onclick: () => set({ view: key }) }, name)), tabs = h('nav', { 'aria-label': 'Views' }, ways), told = h('p', {});
  const provinces = provinceNames(ground);
  let timer = 0, match = null;

  function set(change) {
    if ('running' in change || 'at' in change) clearTimeout(timer);
    const { view } = state;
    Object.assign(state, change);
    draw();
    if (state.view !== view) opened(state.view);
    if (state.running) timer = setTimeout(() => set({ at: state.at + 1, running: state.at + 1 < match.last }), 220);
  }
  const tools = { ground, zoom, go, set, compare: realm => set({ view: 'realms', pinned: [...new Set([...state.pinned, realm.id])].slice(-compared) }) };

  /** The one control that took the place of `gone`; none where several look alike. */
  function same(gone) {
    const named = one => (one.classList.contains('play') ? 'play' : `${one.className} ${one.getAttribute('aria-label') ?? ''} ${one.textContent}`);
    const alike = [...root.querySelectorAll(gone.localName)].filter(one => named(one) === named(gone));
    return alike.length === 1 ? alike[0] : null;
  }

  function draw() {
    const held = root.contains(document.activeElement) && document.activeElement;
    for (const [i, [key]] of VIEWS.entries()) state.view === key ? ways[i].setAttribute('aria-current', 'page') : ways[i].removeAttribute('aria-current');
    main.replaceChildren(VIEWS.find(([key]) => key === state.view)[2](match, state, tools));
    bottom.replaceChildren(timeline(match, state, set));
    // Drawn anew, a button is another one: the focus stays in the panel, else the keys would go to the game below.
    if (held && !held.isConnected) (same(held) ?? root).focus({ preventScroll: true });
  }

  /** A newer reading of the match: who looks at the present stays there, who looks back keeps the moment. */
  function update(data) {
    const newest = !match || state.at === match.last, minute = match ? state.at * match.minutes : 0;
    match = { ...readMatch(data), provinces: provinces(data) };
    state.at = newest ? match.last : Math.min(match.last, Math.round(minute / match.minutes));
    state.pinned ??= [...new Set([match.you, ...match.best('tiles', match.last, compared)])].slice(0, compared).map(realm => realm.id);
    const buildings = sum(match.realms.flatMap(realm => Object.values(realm.buildings)));
    told.textContent = `${match.name ? `${match.name}: ` : ''}${match.realms.length} realms, ${whole(buildings)} buildings`;
    draw();
  }

  /** The live map begins at the place last looked at here, else at the asker's capital. */
  const live = () => {
    if (!match) return;
    const { seen } = state, [x, y] = seen ?? match.you.tcs[0] ?? [match.side / 2, match.side / 2];
    map(...(seen && !state.picked ? ashore(match, ground, x, y) : [x, y]), Boolean(seen));
  };
  root.tabIndex = -1;
  root.replaceChildren(h('div', { class: 'topbar' }, h('h1', {}, 'The Overseer'), told, tabs, h('div', { class: 'ways' }, h('button', { type: 'button', class: 'back', onclick: live }, 'Map without fog'), h('button', { type: 'button', class: 'back', onclick: () => go() }, 'Back to my game'))), main, bottom);
  fit();
  addEventListener('resize', fit);
  const stop = () => { clearTimeout(timer); removeEventListener('resize', fit); };
  return { set, state, update, stop };
}
