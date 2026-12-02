import { playerCivilisation } from '/interface/diplomacy/civilisations.js';
import { civilisationEmblem } from '/interface/diplomacy/emblems.js';
import { initSeats } from './civ/seats.js';

const ages = ['Dark Age', 'Feudal Age', 'Castle Age', 'Imperial Age'];
const groups = [['building', 'Buildings'], ['unit', 'Units'], ['tech', 'Technologies']];
const el = id => document.getElementById(id);

function element(tag, text) {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

function showTree(sheet, civ, kind, showUnavailable, query) {
  const heading = element('div');
  heading.className = 'civilisation-heading';
  heading.append(civilisationEmblem(civ), element('h3', civ.name));
  const description = element('details');
  description.open = true;
  description.append(element('summary', 'Civilisation and team bonuses'), element('p', civ.description));
  const tree = element('div');
  tree.className = 'civilisation-ages';
  const nodes = civ.tree.filter(n => (showUnavailable || n.available) && (!kind || n.kind === kind)
    && n.name.toLocaleLowerCase().includes(query));
  if (!nodes.length) {
    sheet.replaceChildren(heading, description, element('p', 'No matching entries.'));
    return;
  }
  ages.forEach((age, index) => {
    const column = element('section');
    column.append(element('h4', age));
    for (const [category, label] of groups) {
      const entries = nodes.filter(n => n.kind === category && (n.age || 1) === index + 1);
      if (!entries.length) continue;
      const list = element('ul');
      for (const entry of entries) {
        const item = element('li', entry.name);
        if (!entry.available) {
          item.className = 'civilisation-unavailable-node';
          item.append(element('small', 'Unavailable'));
        }
        list.append(item);
      }
      column.append(element('h5', label), list);
    }
    tree.append(column);
  });
  sheet.replaceChildren(heading, description, tree);
}

export function initCivilisations(readJson) {
  const selector = el('tree-civilisation');
  const search = el('tree-search');
  const dialog = el('civilisation-dialog');
  const sheet = el('civilisation-sheet');
  const button = el('civilisation-tree');
  const roster = new Map();
  const seats = initSeats(roster);
  const details = new Map();
  let activeRequest = 0;
  let focusReturn;
  const get = async path => readJson(await fetch(path, { signal: AbortSignal.timeout(5000) }));
  const pick = select => {
    const id = Number(select.value);
    return roster.has(id) ? id : null;
  };
  const setOptions = () => {
    const options = [...roster.values()].filter(c => c.era !== 'antiquity').map(c => new Option(c.name, c.id));
    const chronicles = [...roster.values()].filter(c => c.era === 'antiquity');
    if (chronicles.length) {
      const group = element('optgroup');
      group.label = 'Chronicles';
      group.append(...chronicles.map(c => new Option(c.name, c.id)));
      options.push(group);
    }
    selector.replaceChildren(...options);
  };
  const ready = get('/civilisations').then(values => {
    values.sort((a, b) => a.name.localeCompare(b.name));
    for (const civ of values) roster.set(civ.id, civ);
    if (!roster.size) return;
    setOptions();
    button.hidden = false;
    seats?.load();
  }).catch(() => {});

  async function render() {
    const request = ++activeRequest;
    const id = pick(selector);
    if (id === null) return;
    try {
      let civ = details.get(id);
      if (!civ) {
        sheet.replaceChildren(element('p', 'Loading tech tree…'));
        civ = await get(`/civilisations/${id}`);
        details.set(id, civ);
      }
      if (request === activeRequest) showTree(sheet, civ, el('tree-kind').value, el('tree-unavailable').checked,
        search.value.trim().toLocaleLowerCase());
    } catch {
      if (request === activeRequest) sheet.replaceChildren(element('p', 'This tech tree could not be loaded.'));
    }
  }
  function open(initial, trigger) {
    focusReturn = trigger;
    if (roster.has(initial)) selector.value = String(initial);
    window.dispatchEvent(new Event('blur'));
    dialog.showModal();
    render();
  }
  for (const control of [selector, el('tree-kind'), el('tree-unavailable')]) {
    control.addEventListener('change', render);
  }
  search.addEventListener('input', render);
  dialog.addEventListener('close', () => focusReturn?.focus());
  el('setup-tech-tree')?.addEventListener('click', event => open(seats?.player(), event.currentTarget));
  button.addEventListener('click', () => {
    if (!dialog.open) open(playerCivilisation(window.aoeDiplomacy?.viewer)?.civilisation, button);
  });

  return {
    async selection(count) {
      await ready;
      if (!roster.size) return undefined;
      return seats?.selection(count);
    },
  };
}
