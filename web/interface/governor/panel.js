import { byId, mountPanel, renderFields } from '/interface/menu/render.js';
import { reportGovernor } from '/interface/hierarchy/mount.js';
import { initProvince } from '/interface/selection/province.js';

// Codes of the Governor's four orders; crates/client/src/village/steward/governor.rs reads them.
const orders = [
  ['governor-focus', 'Focus', 'Set focus', 3, "Set the resource mix of the province's Stewards"],
  ['governor-found-town', 'Town', 'Found town here', 4, 'Found a Town Center near this building'],
  ['governor-train-steward', 'Steward', 'Train Steward here', 5, 'Train a Steward at this building'],
  ['governor-release', 'Release', 'Release', 6, 'Take back the order: the Governor decides again'],
];
// One resource at full weight, or an even split.
const presets = [
  ['Food', [100, 0, 0, 0]], ['Wood', [0, 100, 0, 0]], ['Gold', [0, 0, 100, 0]],
  ['Stone', [0, 0, 0, 100]], ['Balanced', [25, 25, 25, 25]],
];

export function initGovernor() {
  const panel = mountPanel('governor-panel', `
    <p id="governor-status" role="status"></p>
    <label id="governor-chooser">Focus <select id="governor-focus-select" aria-label="Governor focus"></select><button id="governor-switch" type="button" title="Show the Vassal of this Castle">Vassal</button></label>
    <div id="governor-orders"></div>`);
  const select = byId('governor-focus-select');
  presets.forEach(([name], i) => select.append(Object.assign(document.createElement('option'), { value: String(i), textContent: name })));
  const send = code => window.aoeBuildings?.command?.(18, code);
  for (const [id, label, name, code, title] of orders) {
    const button = Object.assign(document.createElement('button'), { id, type: 'button', textContent: label, title: name + ': ' + title, ariaLabel: name });
    button.addEventListener('click', () => send(code));
    byId('governor-orders').append(button);
  }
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
  let shown = '';
  window.aoeGovernor = {
    settings() { return Uint8Array.from(presets[Number(select.value)][1]); },
    update(label, mix, held, province) {
      showProvince(province ? JSON.parse(province) : null);
      reportGovernor(province, label);
      if (!province && byId('selection-content').dataset.card === 'building') {
        delete byId('selection-content').dataset.card;
        cardButton.textContent = 'Building';
      }
      renderFields({ 'governor-panel': { hidden: !label, 'data-held': held } });
      renderFields({ 'governor-status': { textContent: label, title: label } });
      // Show the King's standing focus when it is one of the presets.
      // Only when the standing focus changes: a frame must not undo the player's pick.
      const standing = Array.from(mix).join();
      if (standing !== shown) {
        shown = standing;
        const at = presets.findIndex(([, weights]) => weights.join() === standing);
        if (at >= 0) select.value = String(at);
      }
    },
  };
  return panel;
}
