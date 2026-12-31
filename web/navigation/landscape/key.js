import { groundColours } from '/navigation/landscape/terrain.js';
import { watching } from '/interface/spectate/request.js';

export function initMapKey() {
  const key = document.createElement('div');
  key.id = 'strategic-map-key'; key.hidden = true;
  key.setAttribute('aria-label','Map legend and distance scale');
  key.innerHTML = '<div><span class="forest">Forests</span><span class="fishing-ground">Fishing grounds</span><span class="fields">Fields</span><span class="water">Water</span><span class="holdings">Your holdings</span><span class="foreign">Other realms</span><span class="governed">Your province</span><span class="ungoverned">No Governor yet</span></div><div class="map-scale"><i></i><b></b></div>';
  const field = () => key.style.setProperty('--field-colour', `rgb(${groundColours().field.join(',')})`);
  field();
  window.addEventListener('aoe-ground-colours', field);
  if (watching()) {
    for (const own of key.querySelectorAll('.holdings,.governed,.ungoverned')) own.remove();
    key.querySelector('.foreign').textContent = 'Realms';
  }
  (document.getElementById('playground') ?? document.body).append(key);
  const samples = [
    ['resources', key.querySelectorAll('.forest,.fishing-ground')],
    ['buildings', key.querySelectorAll('.fields')],
    ['ownership', key.querySelectorAll('.holdings,.foreign')],
    ['provinces', key.querySelectorAll('.governed,.ungoverned')],
  ];
  let previous = '';
  return {
    show(value) { key.hidden = !value; },
    update(zoom, scale, enabled) {
      for (const [layer, items] of samples) for (const item of items) {
        if (item.hidden === enabled[layer]) item.hidden = !enabled[layer];
      }
      // From left to right on the screen, which is across the tiles' corners.
      const pixels = 64*Math.SQRT2*zoom*scale;
      if (!(pixels > 0) || !Number.isFinite(pixels)) return;
      const power = 10**Math.floor(Math.log10(90/pixels));
      const span = [1,2,5,10].map(n=>n*power).find(n=>n*pixels>=55) ?? power;
      const next = `${span},${pixels}`;
      if (next === previous) return;
      previous = next;
      key.querySelector('i').style.width = `${span*pixels}px`;
      key.querySelector('b').textContent = `${span.toLocaleString()} tiles across`;
    },
  };
}
