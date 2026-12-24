import { buildableKinds, buildingKinds, names, price } from './catalog.js';

// The groups one click lays out, in the order Rust knows them: the war camp
// mixes the military buildings. Rust lays the group out and prices what fits.
const military = ['Barracks', 'ArcheryRange', 'Stable', 'SiegeWorkshop'];
export const camps = [['War camp', military], ...military.map(kind => [names[kind], [kind]])];
export const campSizes = [5, 10, 20, 50, 100];
// Shared by the close and the far view.
export const camp = { size: 10 };

// What the whole group costs, or nothing while none of it can be built. `build`
// has the state of each building; kinds the player cannot build yet are left out.
export function campPrice(id, rules, build) {
  const count = buildableKinds.length;
  const open = camps[id][1].filter(kind => build[(buildableKinds.indexOf(kind) + count - 1) % count] === 1);
  if (!rules || !open.length) return '';
  const cost = [0, 0, 0, 0];
  for (let at = 0; at < camp.size; at++)
    for (const kind of [open[at % open.length], 'House'])
      rules[buildingKinds.indexOf(kind)].cost.forEach((amount, resource) => { cost[resource] += amount; });
  return price(cost);
}

export function campTitle(id) {
  return `${camp.size} ${id === 0 ? 'military buildings' : camps[id][0]} with ${camp.size} houses`;
}
