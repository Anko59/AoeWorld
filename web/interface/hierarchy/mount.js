import { mountPanel } from '/interface/menu/render.js';
import { managerCard, MENUS } from './card.js';
import { generalManager, governorManager } from './sources.js';

// Where the card shows: the selection centre (the panels report the selected manager here)
// and the far-view hover (tokens.js hands over the node's manager). Both use managerCard.
const reported = new Map();
let host = null, shown = '';

export function initManagerCard() {
  host = mountPanel('manager-card', '');
  host.setAttribute('role', 'region');
  host.setAttribute('aria-label', 'Manager');
  return host;
}

function paint() {
  if (!host) return;
  // A building can hold a Steward and a Governor: the Governor's board is its menu.
  const manager = reported.get('Governor') ?? [...reported.values()][0];
  const key = JSON.stringify(manager ?? null);
  if (key === shown) return;
  shown = key;
  host.hidden = !manager;
  host.dataset.role = manager?.role ?? '';
  host.dataset.layout = manager?.chain ? 'board' : '';
  // A Governor's Overview is a board filling the sheet (province.css).
  const wide = manager?.role === 'Governor';
  host.toggleAttribute('data-wide', wide);
  document.getElementById('selection')?.toggleAttribute('data-board', wide);
  // A role with its own menu takes the whole sheet (card.css).
  const menu = MENUS.has(manager?.role);
  host.toggleAttribute('data-menu', menu);
  document.getElementById('selection')?.toggleAttribute('data-menu', menu);
  host.replaceChildren(...(manager ? [managerCard(manager, { size: 'full' })] : []));
}

// Each role panel calls this with its manager, or null when it hides.
export function reportManager(role, manager) {
  if (manager) reported.set(role, manager);
  else reported.delete(role);
  paint();
}

export const reportGovernor = (province, label) =>
  reportManager('Governor', province ? governorManager(JSON.parse(province), label) : null);
export const reportGeneral = values =>
  reportManager('General', values?.length ? generalManager(Array.from(values)) : null);

// Far view: a compact card beside the token the pointer is over.
export function initManagerHover(layer) {
  const tip = Object.assign(document.createElement('div'), { id: 'manager-hover', hidden: true });
  document.body.append(tip);
  const hide = () => { tip.hidden = true; tip.replaceChildren(); };
  layer.addEventListener('pointerover', event => {
    const node = event.target.closest?.('[data-manager]');
    const manager = node?.managerData;
    if (!manager) return hide();
    tip.replaceChildren(managerCard(manager, { size: 'compact' }));
    tip.hidden = false;
    const box = node.getBoundingClientRect();
    tip.style.left = `${Math.max(8, Math.min(innerWidth - tip.offsetWidth - 8, box.left + box.width / 2 - tip.offsetWidth / 2))}px`;
    tip.style.top = `${Math.max(8, box.top - tip.offsetHeight - 8)}px`;
  });
  layer.addEventListener('pointerout', event => {
    if (!event.relatedTarget?.closest?.('[data-manager]')) hide();
  });
  layer.addEventListener('pointerdown', hide);
  return tip;
}

