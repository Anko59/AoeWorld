// The match along the bottom: the dead of every moment, the realms that fell,
// and the moment all displays show. Drag it, or let the match run again.
import { arms } from './arms.js';
import { clamp, clock, h, plot, s, short } from './dom.js';

export function timeline(match, state, set) {
  const dead = match.world('losses').map((value, i, all) => (i ? value - all[i - 1] : 0));
  const most = Math.max(1, ...dead);
  const track = plot((width, height) => {
    const left = 14, right = width - 14, bottom = height - 20, step = (right - left) / match.last;
    const x = i => left + i * step;
    const rows = new Map();
    const drawing = s('svg', { width, height, class: 'chart' },
      dead.map((value, i) => s('rect', { x: x(i) - step * 0.36, y: bottom - (value / most) * (bottom - 30), width: step * 0.72, height: (value / most) * (bottom - 30), class: i <= state.at ? 'dead' : 'dead later' }, s('title', {}, `${clock(i * match.minutes)}: ${short(value)} dead in ${match.minutes} minutes`))),
      Array.from({ length: Math.floor((match.last * match.minutes) / 30) + 1 }, (_, i) => s('text', { x: x((i * 30) / match.minutes), y: height - 5, 'text-anchor': 'middle', class: 'tick' }, clock(i * 30))),
      match.falls.map(({ realm, at }) => {
        const row = rows.get(at) ?? 0;
        rows.set(at, row + 1);
        const place = arms(realm, 13, { x: x(at) - 6.5, y: 2 + row * 13 });
        if (at > state.at) place.setAttribute('opacity', '0.3');
        place.querySelector('title').textContent = `${realm.name} fell at ${clock(at * match.minutes)}`;
        return place;
      }),
      s('line', { x1: x(state.at), x2: x(state.at), y1: 0, y2: bottom, class: 'now' }), s('circle', { cx: x(state.at), cy: bottom, r: 6, class: 'handle' }));
    const move = event => {
      const box = drawing.getBoundingClientRect();
      const x = ((event.clientX - box.left) / box.width) * width;
      set({ at: clamp(Math.round((x - left) / step), 0, match.last), running: false });
    };
    drawing.addEventListener('pointerdown', move);
    drawing.addEventListener('pointermove', event => { if (event.buttons) move(event); });
    return drawing;
  }, 'track');
  return h('footer', { class: 'timeline panel' },
    h('button', { type: 'button', class: 'play', 'aria-label': state.running ? 'Stop' : 'Run the match again', onclick: () => set({ running: !state.running, at: !state.running && state.at === match.last ? 0 : state.at }) }, state.running ? '❚❚' : '▶'),
    h('div', { class: 'moment' }, h('b', {}, clock(state.at * match.minutes)), h('span', {}, state.at === match.last ? 'now' : 'looking back')), track,
    h('p', { class: 'legend' }, 'Bars: the dead. Shields: realms that fell.'));
}
