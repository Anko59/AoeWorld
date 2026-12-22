import { crewStatus } from '../menu/manager.js';
import { mountPanel } from '/interface/menu/render.js';
import { reportRole } from '/interface/menu/roles.js';

export function initAbbot() {
  const panel = mountPanel('abbot-panel', `
    <div id="abbot-status" role="status">
      <strong id="abbot-chain"></strong>
      <span id="abbot-order"></span>
      <span id="abbot-report"></span>
    </div>`);
  window.aoeAbbot = {
    update(label, held) {
      crewStatus('abbot', 'Abbot', 'Monk', label, held);
      reportRole('Abbot', label ? {} : null);
    },
  };
  return panel;
}
