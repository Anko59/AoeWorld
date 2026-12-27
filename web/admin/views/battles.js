// The largest battles: when, where, who fought, and who lost more.
import { arms } from '../arms.js';
import { clock, cut, h, nothing, short, whole } from '../dom.js';
import { provinceAt } from './map.js';

export function largestBattles(match, count, { go, ground }) {
  const { largest } = match.battles;
  if (!largest.length) return nothing('No battle has been fought yet.');
  const lost = battle => battle.sides.reduce((all, side) => all + side.value_lost, 0);
  const most = Math.max(...largest.map(lost));
  return h('ol', { class: 'battles' }, largest.slice(0, count).map(battle => {
    const sides = [...battle.sides].sort((a, b) => b.value_killed - b.value_lost - (a.value_killed - a.value_lost));
    const [best, worst] = [match.realms[sides[0].id], sides.length > 1 && match.realms[sides.at(-1).id]];
    const place = provinceAt(match, ground, battle.x, battle.y);
    return h('li', {}, h('time', {}, clock(battle.at)), arms(best, 20), worst && arms(worst, 20),
      h('span', { class: 'told', title: worst ? `${best.name} beat ${worst.name}` : null }, h('b', {}, cut(best.name, 18)), worst ? ` beat ${cut(worst.name, 18)}` : ' lost men here', h('small', {}, `${place ? `in ${place}, ` : ''}${whole(battle.dead)} dead${sides.length > 2 ? `, ${sides.length} realms` : ''}`)),
      h('span', { class: 'force', style: `width:${(100 * lost(battle)) / most}%` }, sides.map(side => h('i', { style: `flex:${side.value_lost};background:${match.realms[side.id].colour}`, title: `${match.realms[side.id].name} lost ${whole(side.lost)} men worth ${short(side.value_lost)}` }))),
      h('button', { type: 'button', onclick: () => go(battle.x, battle.y) }, 'Go'));
  }));
}
