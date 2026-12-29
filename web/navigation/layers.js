import { icon, entityIcon } from '/interface/ui-art.js';
// These keys are reserved only while the strategic scene is on screen.
export function initLayers(changed) {
  const control = document.createElement('nav');
  control.id = 'strategic-layers';
  control.setAttribute('aria-label', 'Map layers');
  control.hidden = true;
  document.body.append(control);
  // F8 belongs to the performance overlay.
  const filters = [
    ['ownership', 'Land', 'Ownership', entityIcon('Castle')],
    ['armies', 'Armies', 'Armies', icon('commands', 'military', 'soldier')],
    ['economy', 'Workers', 'Economy', entityIcon('Villager')],
    ['threats', 'Threats', 'Threats', icon('commands', 'attack', 'soldier')],
    ['resources', 'Resources', 'Resources', icon('resources', 'gold', 'gold')],
    ['roads', 'Roads', 'Roads, walls & bridges', entityIcon('Bridge')],
    ['buildings', 'Buildings', 'Buildings', entityIcon('House')],
    ['provinces', 'Provinces', 'Provinces', icon('commands', 'explore', 'scout')],
  ];
  const keys = filters.map(([key]) => key);
  const presets = {
    Default: keys,
    Military: ['ownership', 'armies', 'threats', 'roads', 'buildings'],
    Economy: ['ownership', 'economy', 'resources', 'roads', 'buildings'],
    Political: ['ownership', 'provinces', 'buildings'],
  };
  const names = Object.keys(presets);
  const storage = 'aoeworld.map-layers';
  let active = 'Default', custom = null;
  try {
    const saved = JSON.parse(localStorage.getItem(storage));
    if (keys.every(key => typeof saved?.custom?.[key] === 'boolean')) custom = saved.custom;
    if (names.includes(saved?.active) || (saved?.active === 'Custom' && custom)) active = saved.active;
  } catch { /* Storage may be disabled or unreadable. */ }
  const enabled = {};
  const label = document.createElement('label');
  label.className = 'map-preset';
  label.innerHTML = '<select aria-label="Map preset" aria-keyshortcuts="Shift+F9"></select><span>Shift+F9</span>';
  label.title = 'Cycle map presets (Shift+F9)';
  const picker = label.querySelector('select');
  for (const name of [...names, 'Custom']) picker.add(new Option(name, name));
  control.append(label);
  picker.addEventListener('change', () => {
    apply(picker.value);
    picker.blur();
  });
  const shortcuts = ['F1', 'F2', 'F3', 'F4', 'F5', 'F6', 'F7', 'F9'];
  const buttons = filters.map(([key, label, name, art], i) => {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'dock-btn';
    button.dataset.layer = key;
    const hotkey = shortcuts[i];
    button.innerHTML = art + `<span class="layer-name">${label}</span>` + (hotkey ? `<kbd>${hotkey}</kbd>` : '');
    button.setAttribute('aria-label', name + (hotkey ? ` ${hotkey}` : ''));
    button.title = name + (hotkey ? ` (${hotkey})` : '') + ' · ' + (key === 'ownership' ? 'Held boundaries on explored land, building plots and active Steward and Vassal walking zones'
      : key === 'roads' ? 'Known roads, walls, gates and bridges'
      : key === 'economy' ? 'Workers and economic activity'
      : key === 'provinces' ? 'Borders, names and holders of the provinces; a paler one has no Governor yet'
      : key === 'threats' ? 'Last seen enemies, up to two minutes old; never live positions under fog'
      : `Toggle ${name.toLowerCase()}`);
    button.addEventListener('click', () => toggle(i));
    control.append(button);
    return button;
  });
  function apply(name, notify = true) {
    active = picker.value = name;
    picker.lastElementChild.disabled = !custom;
    keys.forEach((key, i) => {
      enabled[key] = name === 'Custom' ? custom[key] : presets[name].includes(key);
      buttons[i].setAttribute('aria-pressed', String(enabled[key]));
    });
    if (!notify) return;
    try { localStorage.setItem(storage, JSON.stringify({ active, custom })); } catch { /* Session only. */ }
    changed();
  }
  apply(active, false);
  function toggle(i) {
    const key = keys[i];
    custom = { ...enabled, [key]: !enabled[key] };
    apply('Custom');
  }
  document.addEventListener('keydown', event => {
    if (control.hidden || event.defaultPrevented || event.repeat || event.ctrlKey || event.altKey || event.metaKey
      || document.querySelector('dialog[open]')
      || (event.target instanceof Element && event.target.closest('input,textarea,select,[contenteditable]'))) return;
    if (event.shiftKey) {
      if (event.key !== 'F9') return;
      event.preventDefault();
      apply(names[(names.indexOf(active) + 1) % names.length]);
      return;
    }
    const i = shortcuts.indexOf(event.key);
    if (i < 0 || buttons[i].hidden) return;
    event.preventDefault();
    toggle(i);
  });
  return { enabled,
    // A map without provinces has nothing to switch.
    provinces(value) { buttons[keys.indexOf('provinces')].hidden = !value; },
    show(value) { if (control.hidden !== !value) control.hidden = !value; },
  };
}
