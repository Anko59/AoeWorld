import { buildableKinds, buildingKinds, names, price } from './catalog.js';

// The groups one click lays out, in the order Rust knows them: the war camp
// mixes the military buildings. Rust lays the group out and prices what fits.
const military = ['Barracks', 'ArcheryRange', 'Stable', 'SiegeWorkshop'];
export const camps = [['War camp', military], ...military.map(kind => [names[kind], [kind]])];
export const campSizes = [5, 10, 20, 50, 100];
// Shared by the close and the far view: the size of the game's camps, the
// camps the player laid out, and which of those the villagers' button places
// (-1 for the game's own).
export const camp = { size: 10, own: [], chosen: -1 };

const listeners = new Set();
export function onCamps(listener) { listeners.add(listener); }
export function campsChanged() { for (const listener of listeners) listener(); }

const costOf = (rules, codes) => {
  const cost = [0, 0, 0, 0];
  for (const code of codes) rules[code].cost.forEach((amount, resource) => { cost[resource] += amount; });
  return cost;
};
const canBuild = (kind, build) => {
  const count = buildableKinds.length;
  return build[(buildableKinds.indexOf(kind) + count - 1) % count] === 1;
};

// What the whole group costs, or nothing while none of it can be built. `build`
// has the state of each building; kinds the player cannot build yet are left out.
export function campPrice(id, rules, build) {
  const open = camps[id][1].filter(kind => canBuild(kind, build));
  if (!rules || !open.length) return '';
  const codes = [];
  for (let at = 0; at < camp.size; at++) codes.push(buildingKinds.indexOf(open[at % open.length]), buildingKinds.indexOf('House'));
  return price(costOf(rules, codes));
}

// The same for a camp the player laid out: rows of kind, x, y and turned.
export const siteKinds = sites => Array.from({ length: sites.length / 4 }, (_, at) => sites[at * 4]);
export const sitesCost = (rules, sites) => costOf(rules, siteKinds(sites));
export function ownPrice(index, rules, build) {
  const open = siteKinds(camp.own[index]?.sites ?? []).filter(code => canBuild(buildingKinds[code], build));
  return rules && open.length ? price(costOf(rules, open)) : '';
}

export function campTitle(id) {
  return `${camp.size} ${id === 0 ? 'military buildings' : camps[id][0]} with ${camp.size} houses`;
}
export const ownTitle = index => `${camp.own[index].name} · ${camp.own[index].sites.length / 4} buildings`;
