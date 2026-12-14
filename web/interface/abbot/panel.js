import { byId, mountPanel, renderFields } from '/interface/menu/render.js';

// Codes of the Abbot's four orders; crates/client/src/village/steward/abbot.rs reads them.
const orders = [
  ['abbot-attach-general', 'General', 'Attach to General', 7, 'Follow the nearest General: the monks heal its army'],
  ['abbot-attach-town', 'Town', 'Attach to town', 8, 'Serve the nearest town: the monks fetch relics for its Monastery'],
  ['abbot-collect-relics', 'Relics', 'Collect relics', 9, 'Send the monks for relics around where the Abbot stands'],
  ['abbot-release', 'Release', 'Release', 10, 'Take back the order: the Abbot decides again'],
];

export function initAbbot() {
  const panel = mountPanel('abbot-panel', `
    <p id="abbot-status" role="status"></p>
    <div id="abbot-orders"></div>`);
  const send = code => window.aoeBuildings?.command?.(18, code);
  for (const [id, label, name, code, title] of orders) {
    const button = Object.assign(document.createElement('button'), { id, type: 'button', textContent: label, title: name + ': ' + title, ariaLabel: name });
    button.addEventListener('click', () => send(code));
    byId('abbot-orders').append(button);
  }
  window.aoeAbbot = {
    update(label, held) {
      renderFields({ 'abbot-panel': { hidden: !label, 'data-held': held } });
      renderFields({ 'abbot-status': { textContent: label, title: label } });
    },
  };
  return panel;
}
