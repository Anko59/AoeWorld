import { icon } from '/interface/ui-art.js';
import { civilisationEmblem } from '/interface/diplomacy/emblems.js';
import { ages, treeModel } from './model.js';
import { connectTree } from './links.js';

const art = {
  building: ['units', 'towncenter'],
  unit: ['units', 'soldier'],
  tech: ['technologies', 'technology'],
};

function element(tag, text, className) {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  if (className) node.className = className;
  return node;
}

function portrait(node) {
  const [group, fallback] = art[node.kind];
  const mark = element('span', '', 'technology-icon');
  mark.innerHTML = icon(group, Number.isSafeInteger(node.id) ? node.id : -1, fallback);
  mark.querySelector('.fallback-icon')?.setAttribute('viewBox', '0 0 48 48');
  mark.setAttribute('aria-hidden', 'true');
  return mark;
}

function card(node) {
  const tile = element('div', '', 'technology-tile');
  tile.dataset.node = String(node.key);
  tile.title = [node.name, node.linkedFrom && `Linked from ${node.linkedFrom}`,
    !node.available && 'Unavailable'].filter(Boolean).join('\n');
  tile.append(portrait(node), element('span', node.name, 'technology-name'));
  if (!node.available) {
    tile.dataset.unavailable = '';
    tile.append(element('small', 'Unavailable', 'technology-status'));
  }
  return tile;
}

function grid(rows) {
  const frame = element('div', '', 'technology-grid');
  frame.setAttribute('role', 'table');
  frame.setAttribute('aria-label', 'Technology tree by building and age');
  const headers = element('div', '', 'technology-ages');
  headers.setAttribute('role', 'row');
  for (const name of ['Building', ...ages]) {
    const heading = element('div', name);
    heading.setAttribute('role', 'columnheader');
    headers.append(heading);
  }
  const tiles = new Map();
  frame.append(headers);
  for (const { site, columns } of rows) {
    const row = element('div', '', 'technology-row');
    row.setAttribute('role', 'row');
    const key = element('div', '', 'technology-site');
    key.setAttribute('role', 'rowheader');
    if (site) key.append(portrait(site));
    key.append(element('strong', site?.name ?? 'Other'));
    row.append(key);
    for (const nodes of columns) {
      const cell = element('div', '', 'technology-cell');
      cell.setAttribute('role', 'cell');
      for (const node of nodes) {
        const tile = card(node);
        tiles.set(node.key, tile);
        cell.append(tile);
      }
      row.append(cell);
    }
    frame.append(row);
  }
  return { frame, tiles };
}

export function showTree(sheet, civ, filters) {
  const heading = element('div', '', 'civilisation-heading');
  const bonuses = element('details');
  bonuses.append(element('summary', 'Civilisation and team bonuses'), element('p', civ.description));
  heading.append(civilisationEmblem(civ), element('h3', civ.name), bonuses);
  const { rows, links } = treeModel(civ.tree, filters);
  if (!rows.length) {
    sheet.replaceChildren(heading, element('p', 'No matching entries.'));
    return;
  }
  const { frame, tiles } = grid(rows);
  sheet.replaceChildren(heading, frame);
  if (links.length) return connectTree(frame, tiles, links);
}
