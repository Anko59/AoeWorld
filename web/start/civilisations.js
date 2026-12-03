import { playerCivilisation } from '/interface/diplomacy/civilisations.js';
import { initSeats } from './civ/seats.js';
import { showTree } from './tree/view.js';

const el = id => document.getElementById(id);

function element(tag, text) {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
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
  let disconnectTree;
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
    if (!dialog.open) return;
    const request = ++activeRequest;
    const id = pick(selector);
    if (id === null) return;
    try {
      let civ = details.get(id);
      if (!civ) {
        disconnectTree?.();
        sheet.replaceChildren(element('p', 'Loading tech tree…'));
        civ = await get(`/civilisations/${id}`);
        details.set(id, civ);
      }
      if (request !== activeRequest) return;
      disconnectTree?.();
      disconnectTree = showTree(sheet, civ, {
        kind: el('tree-kind').value,
        showUnavailable: el('tree-unavailable').checked,
        query: search.value.trim().toLocaleLowerCase(),
      });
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
  dialog.addEventListener('close', () => {
    activeRequest++;
    disconnectTree?.();
    disconnectTree = undefined;
    focusReturn?.focus();
  });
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
