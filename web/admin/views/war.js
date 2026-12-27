// War: who kills whom, who trades men well, what the armies are made of.
import { arms } from '../arms.js';
import { gridLines, lineChart, timeAxis, unrecorded } from '../charts/lines.js';
import { names } from '../charts/names.js';
import { ceiling, clamp, cut, h, nothing, panel, percent, plot, s, short, sum, whole } from '../dom.js';
import { largestBattles } from './battles.js';

const FORCES = [['inf', 'Infantry', '#8a5a2b'], ['ran', 'Archers', '#3f7a4d'], ['cav', 'Cavalry', '#2f6596'], ['sie', 'Siege', '#b0522a'], ['sup', 'Others', '#7d6a99']];

/** Rows kill, columns die: the darker, the more. */
function killMatrix(match, at, width, height) {
  const wars = match.warsAt(at);
  if (!wars.length) return nothing(match.peace(at));
  // The deadliest wars bring their two sides, which then stand beside each other as blocks.
  const near = [];
  for (const { a, b } of wars) if (near.length < 14) near.push(...[a, b].filter(realm => !near.includes(realm)));
  const between = (x, y) => sum(wars.filter(war => (war.a === x && war.b === y) || (war.a === y && war.b === x)).map(war => war.killsA + war.killsB));
  for (let i = 1; i < near.length; i += 1) {
    const next = near.slice(i).reduce((best, one) => (between(near[i - 1], one) > between(near[i - 1], best) ? one : best));
    near.splice(near.indexOf(next), 1);
    near.splice(i, 0, next);
  }
  const left = 156, top = 34, cell = (width - left - 4) / near.length, tall = (height - top - 4) / near.length;
  const kills = (killer, victim) => {
    const war = wars.find(one => (one.a === killer && one.b === victim) || (one.a === victim && one.b === killer));
    return !war ? 0 : war.a === killer ? war.killsA : war.killsB;
  };
  const most = Math.max(1, ...near.flatMap(killer => near.map(victim => kills(killer, victim))));
  return s('svg', { width, height, class: 'chart matrix' },
    near.map((realm, i) => [
      arms(realm, 16, { x: left + i * cell + cell / 2 - 8, y: 8 }),
      s('text', { x: left - 28, y: top + i * tall + tall / 2 + 4, 'text-anchor': 'end', class: realm.you ? 'name you' : 'name' }, realm.name),
      arms(realm, 16, { x: left - 22, y: top + i * tall + tall / 2 - 9 }),
    ]),
    near.map((killer, row) => near.map((victim, column) => {
      const count = kills(killer, victim);
      const deep = Math.sqrt(count / most);
      return s('g', {}, s('rect', { x: left + column * cell + 1, y: top + row * tall + 1, width: cell - 2, height: tall - 2, class: row === column ? 'self' : 'cell', fill: row !== column && count ? `rgb(150 34 20 / ${0.1 + 0.9 * deep})` : null }, s('title', {}, `${killer.name} killed ${whole(count)} men of ${victim.name}`)),
        count >= most * 0.02 && s('text', { x: left + column * cell + cell / 2, y: top + row * tall + tall / 2 + 5, 'text-anchor': 'middle', class: deep > 0.5 ? 'in light' : 'in' }, short(count)));
    })));
}

/** Killed against lost, both on a scale of tens; above the line a realm trades well. */
function exchange(match, at, width, height) {
  const left = 46, bottom = height - 34, top = 10, right = width - 12;
  const top_ = Math.max(...match.realms.flatMap(realm => ['kills', 'losses'].map(name => match.fought(name, realm, at))));
  if (!top_) return nothing(match.peace(at));
  const high = Math.log10(top_ * 1.4), low = Math.max(0, high - 2.4), least = 10 ** low;
  const place = value => clamp(Math.log10(Math.max(1, value)), low, high);
  // The least stand a little inside, clear of the numbers of the axes.
  const x = value => left + 14 + ((right - left - 14) * (place(value) - low)) / (high - low);
  const y = value => bottom - 14 - ((bottom - top - 14) * (place(value) - low)) / (high - low);
  const shown = match.realms.filter(realm => match.fought('kills', realm, at) + match.fought('losses', realm, at) > least);
  const most = (name, count) => [...match.realms].sort((a, b) => match.fought(name, b, at) - match.fought(name, a, at)).slice(0, count);
  const named = new Set([match.you, ...most('kills', 7), ...most('losses', 4), ...match.best('value', at, 5)]);
  return s('svg', { width, height, class: 'chart' },
    s('path', { d: `M${left} ${bottom}L${x(least)} ${y(least)}L${right} ${top}L${left} ${top}Z`, class: 'favour' }),
    [1, 10, 100, 1e3, 1e4, 1e5].flatMap(ten => [ten, 3 * ten]).filter(value => value > least * 1.2 && value < 10 ** high).map(value => [
      s('line', { x1: x(value), x2: x(value), y1: top, y2: bottom, class: 'grid' }), s('line', { x1: left, x2: right, y1: y(value), y2: y(value), class: 'grid' }),
      s('text', { x: x(value), y: bottom + 15, 'text-anchor': 'middle', class: 'tick' }, short(value)), s('text', { x: left - 6, y: y(value) + 4, 'text-anchor': 'end', class: 'tick' }, short(value)),
    ]),
    s('text', { x: right, y: bottom + 30, 'text-anchor': 'end', class: 'axis' }, 'men lost'), s('text', { x: left + 8, y: top + 14, class: 'axis' }, 'men killed; in the green a realm kills more than it loses'),
    shown.map(realm => s('circle', { cx: x(match.fought('losses', realm, at)), cy: y(match.fought('kills', realm, at)), r: 3 + Math.sqrt(match.of('value', realm, at)) / 55, fill: realm.colour, class: 'bubble' }, s('title', {}, `${realm.name}: killed ${whole(match.fought('kills', realm, at))}, lost ${whole(match.fought('losses', realm, at))}`))),
    names([...named].map(realm => ({ realm, x: x(match.fought('losses', realm, at)), y: y(match.fought('kills', realm, at)), r: 3 + Math.sqrt(match.of('value', realm, at)) / 55 })), { left, right, top: top + 18, bottom }));
}

/** The dead of each ten minutes in the longest wars, one ridge above the other. */
function ridges(match, at, width, height) {
  const wars = match.warsAt(at).slice(0, 8);
  const left = 256, right = width - 50, bottom = height - 22, steps = Math.floor(match.last / match.warStep) + 1;
  const x = step => left + ((right - left) * step * match.warStep) / match.last;
  if (!wars.length) return nothing(match.peace(at));
  const rows = wars.map(war => {
    const dead = Array(steps).fill(0);
    for (const [step, count] of [...war.byA, ...war.byB]) if (step < steps) dead[step] += count;
    // The last ten minutes are not over: they count where they are no calmer than the ten before, else they would look like peace.
    if (steps > 2 && dead.at(-1) < dead.at(-2)) dead.pop();
    return { war, dead };
  });
  const most = Math.max(1, ...rows.flatMap(row => row.dead));
  const both = ({ a, b }) => `${cut(a.name, Math.max(14, 28 - b.name.length))} – ${cut(b.name, Math.max(14, 28 - a.name.length))}`;
  const high = (bottom - 34) / rows.length;
  return s('svg', { width, height, class: 'chart' },
    timeAxis({ x: i => x(i / match.warStep), last: match.last, minutes: match.minutes, top: 24, bottom, at }),
    match.since !== undefined && unrecorded(left, Math.min(right, x(match.since / match.warStep)), 24, bottom),
    rows.map(({ war, dead }, i) => {
      const base = 24 + (i + 1) * high;
      const line = dead.map((count, step) => `${x(step).toFixed(1)} ${(base - (count / most) * high * 1.6).toFixed(1)}`).join('L');
      return [s('path', { d: `M${x(0)} ${base}L${line}L${x(dead.length - 1)} ${base}Z`, class: 'ridge' }),
        arms(war.a, 14, { x: 4, y: base - 14 }), arms(war.b, 14, { x: 21, y: base - 14 }),
        s('text', { x: 40, y: base - 3, class: 'name' }, both(war), s('title', {}, `${war.a.name} – ${war.b.name}`)),
        s('text', { x: width - 4, y: base - 3, 'text-anchor': 'end', class: 'name' }, short(war.killsA + war.killsB))];
    }));
}

function made(match, at, count) {
  const top = match.best('value', at, count);
  const men = realm => sum(FORCES.map(([key]) => match.of(key, realm, at)));
  const most = Math.max(...top.map(men));
  return h('div', { class: 'made' }, h('div', { class: 'key' }, FORCES.map(([, name, colour]) => h('span', {}, h('i', { style: `background:${colour}` }), name))),
    top.map(realm => h('div', { class: 'row' }, h('span', { class: 'who' }, arms(realm, 17), realm.name),
      h('span', { class: 'parts', style: `width:${percent(men(realm), most)}%` }, FORCES.map(([key, name, colour]) => h('i', { style: `flex:${match.of(key, realm, at)};background:${colour}`, title: `${name}: ${whole(match.of(key, realm, at))}` }))),
      h('b', {}, short(men(realm))))));
}

function deaths(match, at, width, height) {
  const total = match.world('losses');
  const rate = total.map((value, i) => (i ? Math.max(0, value - total[i - 1]) / match.minutes : 0));
  const left = 46, bottom = height - 22, top = 8, max = ceiling(Math.max(...rate));
  const x = i => left + ((width - left - 10) * i) / match.last, y = value => bottom - ((bottom - top) * value) / max;
  return s('svg', { width, height, class: 'chart' }, gridLines({ y, max, left, right: width - 10, parts: 2 }),
    rate.map((value, i) => s('rect', { x: x(i) - 2.5, y: y(value), width: 5, height: bottom - y(value), class: 'dead' })), timeAxis({ x, last: match.last, minutes: match.minutes, top, bottom, at }));
}

function conquestRow({ seconds, winner, loser, kind, x, y }, go) {
  const time = Math.floor(seconds / 60) + ':' + String(Math.floor(seconds % 60)).padStart(2, '0');
  const action = {
    seat: `captured ${loser}’s domain`,
    manager: `killed ${loser}’s manager`,
    king: `killed ${loser}’s King`,
    kingdom: `took ${loser}’s kingdom`,
  }[kind];
  return h('li', {}, h('button', { type: 'button', onclick: () => go(x, y) }, `${time} · ${winner} ${action} at (${x}, ${y})`));
}

export function warView(match, { at, conquests }, tools) {
  const late = match.since === undefined ? '' : `; ${match.sinceWhen}`;
  const strongest = match.best('value', at, 8);
  const log = match.conquests.filter(event => at === match.last || event.seconds <= at * match.minutes * 60);
  const switchLog = (show, label) => h('span', { class: 'seg' }, h('button', { type: 'button', onclick: () => tools.set({ conquests: show }) }, label));
  return h('div', { class: 'view war' },
    panel('Who kills whom', `the realm on the left kills, the one above dies${late}`, plot((width, height) => killMatrix(match, at, width, height))),
    panel('Trading men', `the larger, the more its army is worth${late}`, plot((width, height) => exchange(match, at, width, height))),
    panel('Worth of the armies', 'what it would cost to train them again', plot((width, height) => lineChart(strongest.map(realm => ({ realm, values: match.series.value[realm.id] })), { width, height, minutes: match.minutes, at }))),
    panel('What the armies are made of', 'men of the strongest', made(match, at, 9)),
    conquests
      ? panel('Conquests', switchLog(false, 'Show wars'), h('ol', { id: 'conquests' }, log.map(event => conquestRow(event, tools.go))))
      : panel('How the wars burned', log.length ? switchLog(true, 'Conquests') : 'dead of both sides in each ten minutes', plot((width, height) => ridges(match, at, width, height))),
    match.battles
      ? panel('The largest battles', `${whole(match.battles.fought)} fought so far; the bar is the worth of the dead`, largestBattles(match, 6, tools))
      : panel('Dead in all wars', 'each minute', plot((width, height) => deaths(match, at, width, height))));
}
