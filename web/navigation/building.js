import { camp, camps, campPrice, campSizes, campTitle, onCamps, ownPrice, ownTitle } from '/interface/menu/camp.js';
import { buildingKind, FARM_TIP, names, onNativeCatalog } from '/interface/menu/catalog.js';
import { entityIcon, icon } from '/interface/ui-art.js';
import { iconGrid } from '/navigation/cockpit/grid.js';

// Build from far zoom: one click on a building icon arms its footprint, the
// next click on the map places it. No drop-down; availability is Rust's.
const prompt = 'Choose a building, then place its foundation. The selected villagers build it, or else nearby ones.';
export function initFarBuilding(panel) {
  const form = document.createElement('section');
  form.id = 'far-building';
  form.setAttribute('aria-label', 'Build from kingdom view');
  form.innerHTML = `<div class="far-slot"></div><p role="status" class="far-status">${prompt}</p>`;
  panel.append(form);
  let buildable = [], rules, grid = iconGrid('Building type', [], pick);
  function pick(id) {
    window.aoeNavigation?.production?.reset();
    window.aoeBuildings?.command(27, id);
    chosen = id; group = ownGroup = -1; mark();
    status.textContent = 'Click a clear site · the selected villagers build, or else nearby ones · Esc or right-click cancels.';
    document.getElementById('scene')?.focus();
  }
  function bind() {
    rules = window.aoeBuildings?.buildings;
    buildable = [];
    rules?.forEach((row, id) => {
      if (!row.buildable) return;
      const kind = buildingKind(id);
      buildable.push({ id, label: names[kind] ?? kind, art: entityIcon(kind) });
    });
    const updated = iconGrid('Building type', buildable, pick);
    grid.grid.replaceWith(updated.grid);
    grid = updated;
    mark();
  }
  onNativeCatalog(() => { rules = undefined; });
  const campGrid = iconGrid('War camp', camps.map(([label, kinds], id) =>
    ({ id, label, art: id === 0 ? icon('commands', 'military', 'soldier') : entityIcon(kinds[0]) })), id => {
    window.aoeNavigation?.production?.reset();
    window.aoeBuildings?.command(32, id, 0, camp.size);
    chosen = -1; group = id; ownGroup = -1; mark();
    status.textContent = 'Click where it should stand · select villagers first to send them · Esc cancels.';
    document.getElementById('scene')?.focus();
  });
  const sizes = document.createElement('div');
  sizes.className = 'far-row'; sizes.setAttribute('role', 'group'); sizes.setAttribute('aria-label', 'War camp size');
  sizes.append('War camp', ...campSizes.map(count => {
    const chip = document.createElement('button');
    chip.type = 'button'; chip.className = 'far-chip'; chip.textContent = String(count);
    chip.title = `${count} buildings, each with a house`;
    chip.addEventListener('click', () => {
      camp.size = count; mark(); priceCamps();
      if (group >= 0 && document.getElementById('scene')?.dataset.orderMode === 'build') window.aoeBuildings?.command(32, group, 0, camp.size);
    });
    return chip;
  }));
  // The camps the player laid out, and the window that edits them.
  const ownRow = document.createElement('div');
  ownRow.className = 'far-row'; ownRow.setAttribute('role', 'group'); ownRow.setAttribute('aria-label', 'Your war camps');
  const drawOwn = () => {
    const edit = document.createElement('button');
    edit.type = 'button'; edit.className = 'far-chip'; edit.textContent = 'Edit war camp';
    edit.addEventListener('click', () => window.aoeCamps?.open());
    ownRow.replaceChildren(...camp.own.map(({ name }, index) => {
      const chip = document.createElement('button');
      chip.type = 'button'; chip.className = 'far-chip'; chip.textContent = name;
      chip.addEventListener('click', () => {
        window.aoeNavigation?.production?.reset();
        window.aoeBuildings?.command(33, index);
        chosen = group = -1; ownGroup = index; mark();
        status.textContent = 'Click where it should stand · R turns it · Esc cancels.';
        document.getElementById('scene')?.focus();
      });
      return chip;
    }), edit);
    ownGroup = -1; mark(); priceCamps();
  };
  form.querySelector('.far-slot').append(grid.grid, sizes, campGrid.grid, ownRow);
  const status = form.querySelector('p');
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.id = 'far-footprint'; svg.setAttribute('hidden', ''); svg.setAttribute('aria-hidden', 'true');
  document.body.append(svg);
  let visible = false, state = [], signature = '', chosen = -1, group = -1, ownGroup = -1;
  const mark = () => {
    buildable.forEach(({ id }) => grid.set(id, { selected: id === chosen }));
    camps.forEach((_, id) => campGrid.set(id, { selected: id === group }));
    camp.own.forEach((_, index) => ownRow.children[index]?.setAttribute('aria-pressed', String(index === ownGroup)));
    sizes.querySelectorAll('button').forEach(chip => chip.setAttribute('aria-pressed', String(Number(chip.textContent) === camp.size)));
  };
  function priceCamps() {
    const rules = window.aoeBuildings?.buildings;
    camps.forEach((_, id) => {
      const cost = campPrice(id, rules, state);
      campGrid.set(id, { enabled: cost !== '',
        title: `${campTitle(id)} · ${cost || 'needs resources, the required age and prerequisite buildings'}` });
    });
    camp.own.forEach((_, index) => {
      const chip = ownRow.children[index], cost = ownPrice(index, rules, state);
      if (!chip) return;
      chip.disabled = cost === '';
      chip.title = `${ownTitle(index)} · ${cost || 'nothing of it can be built yet'}`;
    });
  }
  drawOwn();
  onCamps(drawOwn);
  return {
    ready(values) {
      state = Array.from(values);
      if (rules !== window.aoeBuildings?.buildings) bind();
      buildable.forEach(({ id, label }) => {
        const ok = state[id] === 1;
        const tip = ok && buildingKind(id) === 'Farm' ? ` · ${FARM_TIP}` : '';
        grid.set(id, { enabled: ok, title: `${label}${ok ? tip : ' · needs resources, the required age and prerequisite buildings'}` });
      });
      priceCamps();
    },
    show(value) { visible = value; if (!value) svg.setAttribute('hidden', ''); },
    preview(values, reason) {
      svg.toggleAttribute('hidden', !visible || values.length < 9);
      const next = Array.from(values).join(',');
      if (next !== signature) {
        signature = next;
        svg.replaceChildren();
        for (let at = 1; at + 7 < values.length; at += 8) {
          const polygon = document.createElementNS(svg.namespaceURI, 'polygon');
          polygon.setAttribute('points', Array.from(values.slice(at, at + 8)).reduce((s, n, i) => s + (i % 2 ? ',' : ' ') + n, '').trim());
          svg.append(polygon);
        }
        svg.dataset.valid = String(values[0] === 1);
      }
      status.dataset.invalid = String(values.length > 0 && values[0] !== 1);
      if (values.length && status.textContent !== reason) status.textContent = reason;
    },
    result(message) { status.dataset.invalid = String(!message.startsWith('Accepted') && !message.startsWith('Submitting')); status.textContent = message; },
    reset() { svg.setAttribute('hidden', ''); signature = ''; chosen = group = ownGroup = -1; mark(); status.textContent = prompt; },
  };
}
