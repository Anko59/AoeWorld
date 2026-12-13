import { civilisationEmblem } from '/interface/diplomacy/emblems.js';

const make = (tag, text) => {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  return node;
};

function card(civ) {
  const button = make('button');
  button.type = 'button';
  button.className = 'civilisation-card';
  button.dataset.civilisationId = civ ? String(civ.id) : '';
  if (civ) button.append(civilisationEmblem(civ));
  button.append(make('strong', civ?.name ?? 'Homeland'), make('span', civ ? civ.summary : 'The civilisation nearest the start'));
  return { button, search: [civ?.name ?? 'Homeland', civ?.summary].filter(Boolean).join(' ').toLocaleLowerCase() };
}

export function initPicker(onSelect) {
  const dialog = document.getElementById('civilisation-picker');
  const search = document.getElementById('civilisation-picker-search');
  const gallery = document.getElementById('civilisation-picker-gallery');
  const empty = document.getElementById('civilisation-picker-empty');
  let active;
  const sections = [];
  function filter() {
    const query = search.value.trim().toLocaleLowerCase();
    for (const { section, cards } of sections) {
      for (const entry of cards) entry.button.hidden = !entry.search.includes(query);
      section.hidden = cards.every(entry => entry.button.hidden);
    }
    empty.hidden = sections.some(section => !section.section.hidden);
  }
  search.addEventListener('input', filter);
  gallery.addEventListener('click', event => {
    const value = event.target.closest('button[data-civilisation-id]')?.dataset.civilisationId;
    if (value === undefined || !active) return;
    onSelect(active.seat, value === '' ? null : Number(value));
    dialog.close();
  });
  dialog.addEventListener('close', () => {
    active?.trigger.focus();
    active = undefined;
  });
  return {
    load(roster) {
      for (const [title, options] of [
        ['Standard', [null, ...roster.filter(civ => civ.era !== 'antiquity')]],
        ['Chronicles', roster.filter(civ => civ.era === 'antiquity')],
      ]) {
        if (!options.length) continue;
        const section = make('section');
        const grid = make('div');
        grid.className = 'civilisation-picker-grid';
        const cards = options.map(card);
        grid.append(...cards.map(entry => entry.button));
        section.append(make('h3', title), grid);
        sections.push({ section, cards });
        gallery.append(section);
      }
    },
    open(seat, trigger, selected) {
      active = { seat, trigger };
      search.value = '';
      for (const { cards } of sections) for (const { button } of cards) {
        button.setAttribute('aria-pressed', String(button.dataset.civilisationId === String(selected ?? '')));
      }
      filter();
      gallery.scrollTop = 0;
      dialog.showModal();
      search.focus();
    }
  };
}
