// What each unit does for what it costs, and who kills whom.
import { h, number, plural } from '../dom.js';
import { bars, block, tidy, wide } from './parts.js';

/** A unit with fewer losses than this says too little. */
const ENOUGH = 500;

export function balance({ stats }) {
  const { games, units, square, kills } = stats.balance;
  const fighters = units.filter((u) => ['land', 'siege', 'ship'].includes(stats.kinds[u.kind].group) && u.lost >= ENOUGH);
  const name = (u) => stats.kinds[u.kind].name;
  const ranked = (of, list) => list.map((u) => ({ name: name(u), value: of(u), title: `${number(u.trained)} trained, ${number(u.lost)} lost, ${number(u.kills)} kills` }))
    .sort((a, b) => b.value - a.value).slice(0, 15).map((r) => ({ ...r, text: r.value.toFixed(2) }));
  const trades = ranked((u) => u.kills / u.lost, fighters);
  const worth = ranked((u) => u.destroyed / u.spent, fighters.filter((u) => u.spent > 0 && u.lost <= u.trained));
  const most = Math.max(...kills.flat(), 1);
  return [
    trades.length > 0 && block(`${trades[0].name} trades best`, `${plural(games, 'game')} with a full record, all days. A unit counts with its upgrades, under the first one’s name. Units with ${number(ENOUGH)} losses or more.`,
      h('h3', {}, 'Kills for each unit lost'), bars(trades)),
    worth.length > 0 && block(`Most value for the price: ${worth[0].name}`, 'Price of the units it kills, for each resource spent on training it. 1 means it pays for itself. Units mostly handed out free, such as the first scout, are left out.',
      bars(worth), h('p', { class: 'note' }, "Units only some civilisations have are not listed: their prices are not public. Killing them, or buildings, adds no value here.")),
    wide(block('Who kills whom', 'Row kills column. Darker is more. Point at a square for the number; a narrow screen scrolls sideways.',
      h('div', { class: 'square' }, h('table', {},
        h('thead', {}, h('tr', {}, h('th', {}), square.map((k) => h('th', { scope: 'col' }, h('span', {}, stats.kinds[k].name))))),
        h('tbody', {}, square.map((by, y) => h('tr', {}, h('th', { scope: 'row' }, stats.kinds[by].name),
          square.map((victim, x) => h('td', {
            title: `${stats.kinds[by].name} killed ${number(kills[y][x])} ${stats.kinds[victim].name}`,
            style: `background:color-mix(in oklab, var(--series-1) ${Math.round(100 * Math.sqrt(kills[y][x] / most))}%, var(--surface))`,
          }))))))))),
    block('Every unit', `Totals of ${plural(games, 'game')}.`,
      h('ol', { class: 'ledger' }, h('li', { class: 'head' }, ['Unit', 'Made', 'Lost', 'Kills'].map((t) => h('span', {}, t))),
        [...units].filter((u) => stats.kinds[u.kind].group !== 'building' && u.trained).sort((a, b) => b.trained - a.trained).slice(0, 25)
          .map((u) => h('li', {}, h('span', {}, name(u)), [u.trained, u.lost, u.kills].map((n) => h('b', {}, number(n))))))),
  ].filter(Boolean);
}
