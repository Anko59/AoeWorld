// Every role in every state (#2022): /dev/portraits.html?size=140|64|32.
import { ROLES } from '/interface/hierarchy/medallion.js';
import { portrait, STATES } from '/interface/hierarchy/portrait.js';
import { portraitArt } from '/interface/ui-art.js';

const KINDS = { highchaplain: 'HighChaplain', masterofcoin: 'MasterOfCoin' };
const size = Number(new URLSearchParams(location.search).get('size')) || 64;
const grid = document.querySelector('#grid');
for (const role of ROLES) {
  grid.append(Object.assign(document.createElement('b'), { textContent: role }));
  for (const state of STATES) {
    grid.append(portrait({ role, state, size, image: portraitArt(KINDS[role] ?? role[0].toUpperCase() + role.slice(1)) }));
  }
}
