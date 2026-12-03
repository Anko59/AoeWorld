import { icon, entityIcon } from '/interface/ui-art.js';
// These keys are reserved only while the strategic scene is on screen.
export function initLayers(changed) {
  const control = document.createElement('nav');
  control.id = 'strategic-layers';
  control.setAttribute('aria-label', 'Map layers');
  control.hidden = true;
  document.body.append(control);
  const names = ['Ownership', 'Armies', 'Economy', 'Threats', 'Resources', 'Roads & bridges', 'Provinces'];
  const art = [() => entityIcon('Castle'), () => icon('commands', 'military', 'soldier'), () => entityIcon('Villager'),
    () => icon('commands', 'attack', 'soldier'), () => icon('resources', 'gold', 'gold'), () => entityIcon('Bridge'), () => icon('commands', 'explore', 'scout')];
  const keys = ['ownership', 'armies', 'economy', 'threats', 'resources', 'roads', 'provinces'];
  const enabled = Object.fromEntries(keys.map(key => [key, key !== 'provinces']));
  const buttons = keys.map((key, i) => {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'dock-btn';
    button.dataset.layer = key;
    button.innerHTML = `${art[i]()}<kbd>F${i + 1}</kbd>`;
    button.setAttribute('aria-label', `${names[i]} F${i + 1}`);
    button.title = `${names[i]} (F${i + 1}) · ` + (key === 'ownership' ? 'Held boundaries on explored land, building plots and active Steward and Vassal walking zones'
      : key === 'roads' ? 'Known roads and bridges'
      : key === 'threats' ? 'Last seen enemies, up to two minutes old; never live positions under fog'
      : `Toggle ${names[i].toLowerCase()}`);
    button.setAttribute('aria-pressed', String(enabled[key]));
    button.hidden = key === 'provinces';
    button.addEventListener('click', () => toggle(i));
    control.append(button);
    return button;
  });
  function toggle(i) {
    const key = keys[i];
    enabled[key] = !enabled[key];
    buttons[i].setAttribute('aria-pressed', String(enabled[key]));
    changed();
  }
  document.addEventListener('keydown', event => {
    if (control.hidden || event.defaultPrevented || event.repeat || event.ctrlKey || event.shiftKey || event.altKey || event.metaKey
      || document.querySelector('dialog[open]')
      || (event.target instanceof Element && event.target.closest('input,textarea,select,[contenteditable]'))) return;
    const i = ['F1', 'F2', 'F3', 'F4', 'F5', 'F6', 'F7'].indexOf(event.key);
    if (i < 0 || buttons[i].hidden) return;
    event.preventDefault();
    toggle(i);
  });
  return { enabled, provinces(value) { buttons.at(-1).hidden = !value; }, show(value) { if (control.hidden !== !value) control.hidden = !value; } };
}
