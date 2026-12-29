import { crewStatus } from '../menu/manager.js';
import { mountPanel } from '/interface/menu/render.js';
import { reportRole } from '/interface/menu/roles.js';

export function initRanger() {
  const panel = mountPanel('ranger-panel', `
    <div id="ranger-status" role="status">
      <strong id="ranger-chain"></strong>
      <span id="ranger-order"></span>
      <span id="ranger-report"></span>
    </div>`);
  window.aoeRanger = {
    update(label, held) {
      label = label.replace(/Realm (\d+) at/g, (text, number) => {
        const name = window.aoeDiplomacy?.name?.(Number(number) - 1);
        return name ? name.replaceAll(' · ', ' – ') + ' at' : text;
      });
      crewStatus('ranger', 'Ranger', 'Scout', label, held);
      reportRole('Ranger', label ? {} : null);
    },
  };
  return panel;
}
