// The match along the bottom: the dead of every moment, the realms that fell,
// and the moment all displays show. Drag it, or let the match run again.
import { arms } from './arms.js';
import { clamp, clock, h, marks, plot, s, short } from './dom.js';
import { COLOURS, CROWN, groupOf, happened, words } from './story.js';

/** Conquests and pacts of one step in one mark, the larger the more; a fallen king is a crown. */
function mentions(match, story, now, x, y) {
  const steps = new Map();
  for (const event of story) {
    const key = `${Math.round(event.at)} ${groupOf(event)}`;
    steps.set(key, [...(steps.get(key) ?? []), event]);
  }
  return [...steps].map(([key, events]) => {
    const [at, group] = key.split(' ');
    const told = s('title', {}, `${clock(at * match.minutes)}: ${events.slice(0, 6).map(event => words(match, event)).join('; ')}${events.length > 6 ? ` and ${events.length - 6} more` : ''}`);
    const look = { class: `mark ${group}`, fill: COLOURS[group], opacity: at > now ? 0.3 : null };
    return group === 'king' ? s('path', { ...look, d: CROWN, transform: `translate(${x(at) - 7} ${y - 6})` }, told)
      : s('circle', { ...look, cx: x(at), cy: y, r: 2.5 + Math.min(4, Math.sqrt(events.length)) }, told);
  });
}

export function timeline(match, state, set) {
  const dead = match.world('losses').map((value, i, all) => (i ? value - all[i - 1] : 0));
  const most = Math.max(1, ...dead);
  const track = plot((width, height) => {
    const left = 14, right = width - 14, bottom = height - 20, step = (right - left) / match.last;
    const x = i => left + i * step;
    // Realms that fell in one step stand in two rows beside each other.
    const together = new Map();
    for (const { at } of match.falls) together.set(at, (together.get(at) ?? 0) + 1);
    const rows = new Map(), story = happened(match), high = story.length ? 42 : 30;
    const drawing = s('svg', { width, height, class: 'chart' },
      dead.map((value, i) => s('rect', { x: x(i) - step * 0.36, y: bottom - (Math.max(0, value) / most) * (bottom - high), width: step * 0.72, height: (Math.max(0, value) / most) * (bottom - high), class: i <= state.at ? 'dead' : 'dead later' }, s('title', {}, `${clock(i * match.minutes)}: ${short(value)} dead in ${+match.minutes.toFixed(1)} minutes`))),
      marks(match.last * match.minutes).map(t => s('text', { x: x(t / match.minutes), y: height - 5, 'text-anchor': 'middle', class: 'tick' }, clock(t))),
      match.falls.map(({ realm, at }) => {
        const mine = rows.get(at) ?? 0, columns = Math.ceil(together.get(at) / 2), pitch = Math.min(13, 130 / columns), wide = (columns - 1) * pitch;
        rows.set(at, mine + 1);
        const from = clamp(x(at) - wide / 2, left, right - wide);
        const place = arms(realm, 13, { x: from + Math.floor(mine / 2) * pitch - 6.5, y: 2 + (mine % 2) * 13 });
        if (at > state.at) place.setAttribute('opacity', '0.3');
        place.querySelector('title').textContent = `${realm.name} fell at ${clock(at * match.minutes)}`;
        return place;
      }),
      mentions(match, story, state.at, x, 35),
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
    h('p', { class: 'legend' }, 'Bars: the dead. Shields: realms that fell.', happened(match).length > 0 && ' Brown: towns taken. Crowns: kings killed. Green: pacts.'));
}
