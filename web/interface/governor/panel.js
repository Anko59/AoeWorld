import { byId, mountPanel, renderFields } from '/interface/menu/render.js';
import { reportGovernor } from '/interface/hierarchy/mount.js';
import { initProvince } from '/interface/selection/province.js';
import { reportRole } from '/interface/menu/roles.js';

export function initGovernor() {
  const panel = mountPanel('governor-panel', `
    <p id="governor-status" role="status"></p>
    <div id="governor-chooser"><button id="governor-switch" type="button" title="Show the Vassal of this Castle">Vassal</button></div>`);
  // A Castle with a Governor and a Vassal shows one card at a time (game.css).
  const flip = card => () => { byId("selection-content").dataset.card = card; };
  byId("governor-switch").addEventListener("click", flip("vassal"));
  const back = Object.assign(document.createElement("button"), { id: "vassal-governor-switch", type: "button", textContent: "Governor", title: "Show the Governor of this province" });
  back.addEventListener("click", flip("governor"));
  byId("vassal-heading")?.append(back);
  const showProvince = initProvince((...args) => window.aoeBuildings?.command?.(...args));
  // A Governor sits in a building: the Building button shows that building's own card.
  const cardButton = Object.assign(document.createElement('button'), { id: 'governor-card-switch', type: 'button', textContent: 'Building', title: 'Show the building the Governor sits in' });
  cardButton.addEventListener('click', () => {
    const content = byId('selection-content');
    content.dataset.card = content.dataset.card === 'building' ? 'governor' : 'building';
    cardButton.textContent = content.dataset.card === 'building' ? 'Province' : 'Building';
  });
  byId('governor-chooser').append(cardButton);
  const content = byId('selection-content');
  if (content) new MutationObserver(() => {
    cardButton.textContent = content.dataset.card === 'building' ? 'Province' : 'Building';
  }).observe(content, { attributeFilter: ['data-card'] });
  // The orders live in the command grid; a Focus choice there is read back by Rust.
  let weights = [25, 25, 25, 25];
  const roleState = {
    focus: chosen => { weights = chosen; window.aoeBuildings?.command?.(18, 3); },
  };
  window.aoeGovernor = {
    settings() { return Uint8Array.from(weights); },
    update(label, mix, held, province) {
      showProvince(province ? JSON.parse(province) : null);
      reportGovernor(province, label);
      reportRole('Governor', label ? roleState : null);
      // A Vassal switch left from another Castle must not outlive its Vassal.
      const centre = byId('selection-content');
      if (centre.dataset.card === 'vassal' && byId('vassal-panel')?.hidden !== false) delete centre.dataset.card;
      if (!province && byId('selection-content').dataset.card === 'building') {
        delete byId('selection-content').dataset.card;
        cardButton.textContent = 'Building';
      }
      renderFields({ 'governor-panel': { hidden: !label, 'data-held': held } });
      renderFields({ 'governor-status': { textContent: label, title: label } });
    },
  };
  return panel;
}
