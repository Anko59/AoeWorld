import { playerCivilisation } from '/interface/diplomacy/civilisations.js';

const ages = ['Dark Age', 'Feudal Age', 'Castle Age', 'Imperial Age'];
const groups = [['building', 'Buildings'], ['unit', 'Units'], ['tech', 'Technologies']];
const storageKey = 'aoeworld.skirmish-civilisations';
const el = id => document.getElementById(id);

function element(tag, text) {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
}

function savedChoices() {
  try {
    const value = JSON.parse(sessionStorage.getItem(storageKey));
    if (Array.isArray(value)) return value.slice(0, 100);
  } catch { /* The setup still works when storage is unavailable. */ }
  return [];
}

function showEmblem(img, civilisation) {
  img.hidden = !civilisation?.emblem;
  if (civilisation?.emblem) img.src = civilisation.emblem;
  else img.removeAttribute('src');
}

function showTree(sheet, civ, kind, showUnavailable, query) {
  const heading = element('div');
  heading.className = 'civilisation-heading';
  const emblem = element('img');
  emblem.alt = '';
  showEmblem(emblem, civ);
  heading.append(emblem, element('h3', civ.name));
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
  const choices = savedChoices();
  const picker = el('start-civilisation');
  const opponents = el('start-opponents');
  const opponentRows = el('opponent-civilisation-rows');
  const selector = el('tree-civilisation');
  const search = el('tree-search');
  const dialog = el('civilisation-dialog');
  const sheet = el('civilisation-sheet');
  const button = el('civilisation-tree');
  const roster = new Map();
  const details = new Map();
  let activeRequest = 0;
  let focusReturn;
  const get = async path => readJson(await fetch(path, { signal: AbortSignal.timeout(5000) }));
  const pick = select => {
    const id = Number(select.value);
    return roster.has(id) ? id : null;
  };
  const setOptions = (select, random, initial) => {
    const options = [...roster.values()].filter(c => c.era !== 'antiquity').map(c => new Option(c.name, c.id));
    const chronicles = [...roster.values()].filter(c => c.era === 'antiquity');
    if (chronicles.length) {
      const group = element('optgroup');
      group.label = 'Chronicles';
      group.append(...chronicles.map(c => new Option(c.name, c.id)));
      options.push(group);
    }
    if (random) options.unshift(new Option('Random', ''));
    select.replaceChildren(...options);
    const id = Number(initial);
    if (roster.has(id)) select.value = String(id);
  };
  const remember = (seat, select) => {
    choices[seat] = pick(select);
    try { sessionStorage.setItem(storageKey, JSON.stringify(choices)); } catch { /* The controls keep the choice. */ }
  };
  const changeSeat = (seat, select) => {
    remember(seat, select);
    const era = roster.get(pick(select))?.era;
    if (era) {
      [picker, ...opponentRows.querySelectorAll('select')].forEach((other, index) => {
        const selected = roster.get(pick(other));
        if (index !== seat && selected && selected.era !== era) {
          other.value = '';
          remember(index, other);
        }
      });
    }
    showEmblem(el('start-emblem'), roster.get(pick(picker)));
  };
  function updateRows() {
    if (!roster.size) return;
    const seats = opponents.disabled ? 0 : Math.max(0, Math.min(99, Math.trunc(Number(opponents.value))));
    while (opponentRows.children.length > seats) opponentRows.lastElementChild.remove();
    for (let seat = opponentRows.children.length + 1; seat <= seats; seat += 1) {
      const label = element('label', `AI opponent ${seat} civilisation`);
      const select = element('select');
      setOptions(select, true, choices[seat]);
      select.addEventListener('change', () => changeSeat(seat, select));
      label.append(select);
      opponentRows.append(label);
    }
    el('opponent-civilisations').hidden = !seats;
  }
  const ready = get('/civilisations').then(values => {
    values.sort((a, b) => a.name.localeCompare(b.name));
    for (const civ of values) roster.set(civ.id, civ);
    if (!roster.size) return;
    setOptions(selector, false);
    button.hidden = false;
    if (!picker) return;
    setOptions(picker, true, choices[0]);
    showEmblem(el('start-emblem'), roster.get(pick(picker)));
    el('civilisation-setup').hidden = false;
    updateRows();
    const observer = new MutationObserver(updateRows);
    observer.observe(opponents, { attributes: true, attributeFilter: ['disabled'] });
    opponents.addEventListener('input', updateRows);
    picker.addEventListener('change', () => changeSeat(0, picker));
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
  el('setup-tech-tree')?.addEventListener('click', event => open(pick(picker), event.currentTarget));
  button.addEventListener('click', () => {
    if (!dialog.open) open(playerCivilisation(window.aoeDiplomacy?.viewer)?.civilisation, button);
  });

  return {
    async selection(count) {
      await ready;
      if (!roster.size) return undefined;
      const seats = Array.from({ length: count + 1 }, (_, seat) => {
        const id = Number(choices[seat]);
        return roster.has(id) ? id : null;
      });
      const era = roster.get(seats.find(id => id !== null))?.era;
      return seats.map(id => roster.get(id)?.era === era ? id : null);
    },
  };
}
