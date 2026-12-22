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
  const enabled = Object.fromEntries(keys.map(key => [key, true]));
  const storage = 'aoeworld.map-layers';
  try {
    const saved = JSON.parse(localStorage.getItem(storage));
    for (const key of keys) if (typeof saved?.[key] === 'boolean') enabled[key] = saved[key];
  } catch { /* Storage may be disabled or unreadable. */ }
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
    button.setAttribute('aria-pressed', String(enabled[key]));
    button.addEventListener('click', () => toggle(i));
    control.append(button);
    return button;
  });
  function toggle(i) {
    const key = keys[i];
    enabled[key] = !enabled[key];
    buttons[i].setAttribute('aria-pressed', String(enabled[key]));
    try { localStorage.setItem(storage, JSON.stringify(enabled)); } catch { /* Session only. */ }
    changed();
  }
  document.addEventListener('keydown', event => {
    if (control.hidden || event.defaultPrevented || event.repeat || event.ctrlKey || event.shiftKey || event.altKey || event.metaKey
      || document.querySelector('dialog[open]')
      || (event.target instanceof Element && event.target.closest('input,textarea,select,[contenteditable]'))) return;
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
