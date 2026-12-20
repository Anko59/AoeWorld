import { entityIcon } from '/interface/ui-art.js';
import { ownTitle } from './civ-titles.js';

// One information card for a manager (#2023). It renders a plain `manager` object and has no
// order buttons: role orders stay in the command grid. Fields (all optional but role):
//   role, place, seat, name, area, headcount, limit,
//   order { text, source, held, progress }, report { time, text },
//   under [{ role, label, go }], go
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

export function managerCard(manager, { size = 'full', onGo = send } = {}) {
  const card = element('section', 'manager-card');
  card.dataset.size = size;
  card.dataset.role = manager.role;
  card.setAttribute('aria-label', `${manager.role} card`);
  const portrait = element('span', 'mc-portrait');
  portrait.innerHTML = entityIcon(manager.role);
  const heading = element('div', 'mc-heading');
  heading.append(element('h3', 'mc-title', titleOf(manager)));
  heading.append(element('p', 'mc-role', [manager.role, manager.seat].filter(Boolean).join(' · ')));
  if (manager.name) heading.append(element('p', 'mc-name', manager.name));
  const header = element('div', 'mc-header');
  header.append(portrait, heading);
  card.append(header);

  const counts = [manager.area, manager.headcount, manager.limit].filter(Boolean);
  if (counts.length) card.append(element('p', 'mc-area', counts.join(' · ')));
  card.append(element('hr', 'mc-rule'));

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
  card.append(line);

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
      button.innerHTML = entityIcon(sub.role);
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
