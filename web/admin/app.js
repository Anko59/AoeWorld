// The overseer's page: five views of one match, and one moment for all of them.
import { h, sum, whole } from './dom.js';
import { readMatch } from './match.js';
import { timeline } from './timeline.js';
import { economyView } from './views/economy.js';
import { machineView } from './views/machine.js';
import { readProvinces } from './views/map.js';
import { realmsView } from './views/realms.js';
import { warView } from './views/war.js';
import { worldView } from './views/world.js';

const VIEWS = [['world', 'World', worldView], ['war', 'War', warView], ['economy', 'Economy', economyView], ['realms', 'Realms', realmsView], ['machine', 'Machine', machineView]];

/** `pictures` holds the ground and the province numbers; `go` shows a place of the live world. */
export function start(root, data, { pictures, go }) {
  const match = { ...readMatch(data), ground: { ids: readProvinces(pictures.provinces), side: pictures.provinces.width } };
  const others = match.best('tiles', match.last, 4).filter(realm => !realm.you).slice(0, 3);
  const state = { view: 'world', at: match.last, lens: 'land', measure: 'tiles', running: false, pinned: [match.you.id, ...others.map(realm => realm.id)] };
  /** The page is drawn for 1920 by 1080; a larger screen gets larger text, not emptier panels. */
  const zoom = () => Math.max(1, Math.min(innerWidth / 1920, innerHeight / 1080));
  const fit = () => root.style.setProperty('--zoom', zoom());
  const main = h('main', {}), bottom = h('div', {}), tabs = h('nav', { 'aria-label': 'Views' });
  let timer = 0;

  function set(change) {
    if ('running' in change || 'at' in change) clearTimeout(timer);
    Object.assign(state, change);
    draw();
    if (state.running) timer = setTimeout(() => set({ at: state.at + 1, running: state.at + 1 < match.last }), 220);
  }
  const tools = { pictures, zoom, go, set, compare: realm => set({ view: 'realms', pinned: [...new Set([...state.pinned, realm.id])].slice(-4) }) };

  function draw() {
    if (location.hash.slice(1) !== state.view) history.replaceState(null, '', `#${state.view}`);
    tabs.replaceChildren(...VIEWS.map(([key, name]) => h('button', { type: 'button', 'aria-current': state.view === key && 'page', onclick: () => set({ view: key }) }, name)));
    main.replaceChildren(VIEWS.find(([key]) => key === state.view)[2](match, state, tools));
    bottom.replaceChildren(timeline(match, state, set));
  }

  const buildings = sum(match.realms.flatMap(realm => Object.values(realm.buildings)));
  root.replaceChildren(
    h('div', { class: 'topbar' }, h('h1', {}, 'The Overseer'), h('p', {}, `${match.name}: ${match.realms.length} realms, ${whole(buildings)} buildings`), tabs, h('button', { type: 'button', class: 'back', onclick: () => tools.go() }, 'Back to my realm')),
    main, bottom);
  const asked = location.hash.slice(1);
  if (VIEWS.some(([key]) => key === asked)) state.view = asked;
  fit();
  addEventListener('resize', fit);
  draw();
  return { set, state };
}
