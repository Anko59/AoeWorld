import { byId, mountPanel, renderFields } from '/interface/menu/render.js';

// Codes of the Ranger's three orders; crates/client/src/village/steward/heroes/ranger.rs reads them.
const orders = [
  ['ranger-sweep', 'Sweep', 'Sweep here', 11, 'Send the scouts around the place where the Ranger stands'],
  ['ranger-watch', 'Watch', 'Watch here', 12, 'Post the scouts around the place where the Ranger stands'],
  ['ranger-release', 'Release', 'Release', 13, 'Take back the order: the Ranger decides again'],
];

export function initRanger() {
  const panel = mountPanel('ranger-panel', `
    <div id="ranger-status" role="status">
      <strong id="ranger-chain"></strong>
      <span id="ranger-order"></span>
      <span id="ranger-report"></span>
    </div>
    <div id="ranger-orders"></div>`);
  const send = code => window.aoeBuildings?.command?.(18, code);
  for (const [id, label, name, code, title] of orders) {
    const button = Object.assign(document.createElement('button'), { id, type: 'button', textContent: label, title: name + ': ' + title, ariaLabel: name });
    button.addEventListener('click', () => send(code));
    byId('ranger-orders').append(button);
  }
  window.aoeRanger = {
    update(label, held) {
      renderFields({ 'ranger-panel': { hidden: !label, 'data-held': held } });
      const [role, crew, report, order] = label.split(' · ');
      renderFields({
        'ranger-chain': { textContent: [held && 'King', role, crew].filter(Boolean).join(' › ') },
        'ranger-order': { textContent: order ? 'Order · ' + order : '' },
        'ranger-report': { textContent: report ? 'Report · ' + report : '' },
        'ranger-status': { title: label },
      });
    },
  };
  return panel;
}
