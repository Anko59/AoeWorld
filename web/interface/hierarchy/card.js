import { entityIcon, portraitArt, squadIcon } from '/interface/ui-art.js';
import { ownTitle } from './civ-titles.js';
import { portrait } from './portrait.js';

// One information card for a manager (#2023). It renders a plain `manager` object and has no
// order buttons: role orders stay in the command grid. Fields (all optional but role):
//   role, place, seat, name, area, headcount, limit,
//   order { text, source, held, progress }, report { time, text },
//   under [{ role, label, go, squad { kind, size, capacity, state } }], go,
//   chain [{ role, name, sub, current, go }], chips [text]
// The full card is a board filling the sheet (card.css): a 258px identity column (portrait,
// count { n, max, what }, the superior from the chain), then the order with its `give`
// command, the command line, the report and the force as tiles (#2009).
// `go` is { building: id } (camera + select) or { unit: id } (select); sources.js builds them.
// The heading uses the owner's civilisation title (civ-titles.js: an Earl, a Strategos, a
// Daimyo); the role line below keeps the generic role so the function is always readable.
// Council seat kinds are written without spaces on the wire; titles.js names them in words.
const ROLE_KEYS = { HighChaplain: 'High Chaplain', MasterOfCoin: 'Master of Coin' };

export const goOrder = go => go?.building != null ? [14, 0, go.building]
  : go?.unit != null ? [16, 0, go.unit] : null;

function send(go) {
  const order = goOrder(go);
  if (order) window.aoeBuildings?.command?.(...order);
}

const element = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
};

export const titleOf = manager => {
  const role = ownTitle(ROLE_KEYS[manager.role] ?? manager.role);
  return manager.place ? `${role} of ${manager.place}` : role;
};

// The command line: King › seat › this manager › its force.
function commandLine(chain, onGo) {
  const line = element('ol', 'mc-chain');
  line.setAttribute('aria-label', 'Command line');
  for (const link of chain) {
    const node = element(link.go ? 'button' : 'span', 'mc-link');
    if (link.go) {
      node.type = 'button';
      node.addEventListener('click', () => onGo(link.go));
    }
    if (link.current) node.dataset.current = 'true';
    if (link.role) node.insertAdjacentHTML('afterbegin', entityIcon(link.role));
    const words = element('span', 'mc-words');
    words.append(element('b', '', link.role && !link.current ? link.name : ownTitle(link.name)));
    words.append(element('small', '', link.sub));
    node.append(words);
    const item = element('li');
    item.append(node);
    line.append(item);
  }
  return line;
}

// How full the office or force is, as a bar in the player colour.
function countBar({ n, max, what }) {
  const row = element('div', 'mc-count');
  const bar = element('span', 'mc-bar');
  const full = element('i');
  full.style.width = `${Math.min(100, max ? n * 100 / max : 0)}%`;
  bar.append(full);
  row.append(element('b', '', String(n)), element('span', '', `/ ${max} ${what}`), bar);
  return row;
}

// The link above this manager in the command line, with a jump to them.
function superior(chain, onGo) {
  const link = chain[chain.findIndex(entry => entry.current) - 1];
  if (!link) return null;
  const row = element('div', 'mc-up');
  row.append('↑');
  if (link.role) row.insertAdjacentHTML('beforeend', entityIcon(link.role));
  row.append(element('b', '', ownTitle(link.name)), element('small', '', link.sub));
  if (link.go) {
    const go = element('button', 'mc-up-go', 'Go');
    go.type = 'button';
    go.title = `Show the ${link.name}`;
    go.addEventListener('click', () => onGo(link.go));
    row.append(go);
  }
  return row;
}

// The role's main order, the same button as in the command grid.
function giveButton(command) {
  const give = element('button', 'mc-give', 'Give order on map');
  give.type = 'button';
  give.addEventListener('click', () => document.getElementById(command)?.click());
  return give;
}

// A squad tile: its unit, how many, ten pips of strength and what it is doing.
function squadTile(button, squad) {
  button.classList.add('mc-tile');
  button.dataset.state = squad.state;
  button.innerHTML = squadIcon(squad.kind);
  button.append(element('b', '', String(squad.size)));
  const pips = element('span', 'mc-pips');
  const full = Math.ceil(squad.size * 10 / squad.capacity);
  for (let i = 0; i < 10; i++) pips.append(element('i', i < full ? 'on' : ''));
  button.append(pips, element('small', '', squad.state));
}

// A crew tile: the resource, its villagers when all are known, and the share wanted.
function crewTile(button, crew) {
  button.classList.add('mc-tile', 'mc-crew');
  button.dataset.crew = crew.name.toLowerCase();
  button.append(element('span', 'mc-label', crew.name));
  if (crew.count !== null) button.append(element('b', '', String(crew.count)));
  button.append(element('small', '', crew.note));
}

export function managerCard(manager, { size = 'full', onGo = send } = {}) {
  const card = element('section', 'manager-card');
  card.dataset.size = size;
  card.dataset.role = manager.role;
  const board = size === 'full';
  if (board) card.dataset.layout = 'board';
  if (manager.chain) card.dataset.chain = 'true';
  card.setAttribute('aria-label', `${manager.role} card`);
  const face = portrait({ role: manager.role, image: portraitArt(manager.role), state: manager.state, badge: board });
  face.classList.add('mc-portrait');
  const heading = element('div', 'mc-heading');
  heading.append(element('h3', 'mc-title', titleOf(manager)));
  heading.append(element('p', 'mc-role', [manager.role, manager.seat].filter(Boolean).join(' · ')));
  if (manager.name) heading.append(element('p', 'mc-name', manager.name));
  const header = element('div', 'mc-header');
  header.append(face, heading);
  card.append(header);

  const counts = [manager.area, manager.headcount, manager.limit].filter(Boolean);
  if (counts.length) card.append(element('p', 'mc-area', counts.join(' · ')));
  card.append(element('hr', 'mc-rule'));
  if (board && manager.count) card.append(countBar(manager.count));
  const up = board && manager.chain ? superior(manager.chain, onGo) : null;
  if (up) card.append(up);

  const order = manager.order;
  const line = element('p', 'mc-order');
  const orderText = element('span', 'mc-text', order?.text || 'Own judgement');
  orderText.title = orderText.textContent;
  line.append(element('span', 'mc-label', 'Order'), orderText);
  if (order?.progress) line.append(element('span', 'mc-progress', order.progress));
  const source = order?.held ? 'held by the King' : order?.source;
  if (source) {
    const chip = element('span', 'mc-chip', source);
    chip.dataset.held = String(Boolean(order.held));
    line.append(chip);
  }
  for (const text of manager.chips ?? []) line.append(element('span', 'mc-chip', text));
  if (board && manager.give) line.append(giveButton(manager.give));
  card.append(line);
  if (board && manager.chain) card.append(commandLine(manager.chain, onGo));

  const report = element('p', 'mc-report');
  report.append(element('span', 'mc-label', 'Last report'));
  report.append(element('span', 'mc-text', manager.report
    ? [manager.report.time, manager.report.text].filter(Boolean).join(' · ') : 'none yet'));
  card.append(report);

  if (size === 'full' && manager.under?.length) {
    const row = element('div', 'mc-under');
    row.setAttribute('role', 'list');
    row.setAttribute('aria-label', 'Under him');
    for (const sub of manager.under) {
      const button = element('button', 'mc-sub');
      button.type = 'button';
      button.setAttribute('role', 'listitem');
      button.title = sub.label;
      button.setAttribute('aria-label', sub.label);
      if (board && sub.squad) squadTile(button, sub.squad);
      else if (board && sub.crew) crewTile(button, sub.crew);
      else button.innerHTML = entityIcon(sub.role);
      button.addEventListener('click', () => onGo(sub.go));
      row.append(button);
    }
    card.append(row);
  }
  if (size === 'full' && manager.go) {
    const go = element('button', 'mc-go', 'Go');
    go.type = 'button';
    go.title = `Show the ${manager.role}`;
    go.addEventListener('click', () => onGo(manager.go));
    card.append(go);
  }
  return card;
}
