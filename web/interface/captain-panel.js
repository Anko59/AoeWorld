// The selected Captain's panel. Authoritative values arrive from Rust through
// window.aoeCaptain.update(values); orders leave through the shared callback
// (action 9: Train on/off; action 10: mix slider, role*128+percent).
import { chainMarkup } from './menu/manager.js';
import { reportRole } from '/interface/menu/roles.js';
import { reportCaptain } from '/interface/hierarchy/mount.js';
import { COMPANIES, COMPANY_CAPACITY, crossingText } from '/interface/hierarchy/sources.js';
import { companyIcon } from '/interface/ui-art.js';
import { initCommander } from '/interface/hierarchy/commander.js';
import { byId, mountPanel, renderFields, show } from '/interface/menu/render.js';
import { generalPanel } from './army/general.js';
import { sliders } from '/interface/menu/slider.js';
// values = [] to hide, else [id, soldiers, state, training, pending,
//           mix0..mix4, count0..count4, companies, (leader, kind, size, state)*companies, crossing].
const roles = ['Infantry', 'Archers', 'Cavalry', 'Siege', 'Scouts'];
const states = ['idle', 'marching', 'fighting'];


export function initCaptainPanel() {
  initCommander();
  const trainers = new Set();
  // The Rust callback is stored by buildings.js when the client binds; read it at click time.
  const send = (action, code) => window.aoeBuildings?.command?.(action, code);
  mountPanel('captain-panel', `<div id="captain-modes" role="tablist">
      <button type="button" id="captain-army-tab" role="tab" data-mode="army">Army</button>
      <button type="button" id="captain-trainer" role="tab" data-mode="trainer">Trainer</button></div>
    <div id="captain-army-view"><div id="captain-submodes">
      <span id="captain-marching" class="submode">Marching</span>
      <span id="captain-fighting" class="submode">Fighting</span></div>
      <p id="captain-army"></p><p id="captain-crossing" role="status" hidden></p><div id="captain-battle" class="combat-statistics" hidden></div><ul id="captain-companies" aria-label="Companies"></ul></div>
    <div id="captain-trainer-view"><div id="captain-sliders"></div>
      <button type="button" id="captain-train"></button><p id="captain-train-note"></p></div>`);
  const general = generalPanel(byId('captain-panel'));
  const chain = document.createElement('div');
  chain.id = 'captain-chain';
  chain.title = 'Command hierarchy';
  byId('selection-heading').prepend(chain);
  const mix = sliders(byId('captain-sliders'), roles.map((label, role) => ({
    label, name: label + ' share', step: 5, suffix: '%',
    input: value => send(10, role * 128 + value),
  })));
  let current = null, training = false, roster = '';
  function renderMode(mode) {
    renderFields({
      'captain-panel': { 'data-mode': mode },
      'captain-army-tab': { 'aria-selected': mode === 'army' },
      'captain-trainer': { 'aria-selected': mode === 'trainer' },
      'captain-army-view': { hidden: mode !== 'army' },
      'captain-trainer-view': { hidden: mode !== 'trainer' },
    });
  }
  byId('captain-modes').addEventListener('click', event => {
    const mode = event.target.closest('button')?.dataset.mode;
    if (current === null || !mode) return;
    if (mode === 'trainer') trainers.add(current); else trainers.delete(current);
    renderMode(mode);
  });
  byId('captain-train').addEventListener('click', () => send(9, Number(!training)));
  window.aoeCaptain = {
    // Owned Captains reach the army stream even outside the camera.
    roster(armies, stride) {
      if (!trainers.size) return 0;
      const retired = new Set(trainers);
      for (let at = 0; at < armies.length; at += stride) if (armies[at + 3]) retired.delete(armies[at]);
      for (const id of retired) trainers.delete(id);
      return trainers.size;
    },
    update(values) {
      const commanding = values?.[0] === -1;
      general(commanding ? values : null);
      if (commanding) {
        current = null;
        reportCaptain([]);
        reportRole('Captain', null);
        show('captain-panel', true);
        return;
      }
      reportCaptain(values);
      reportRole('Captain', values?.length ? { training: values[3] === 1 } : null);
      if (!values?.length) {
        current = null;
        show('captain-panel', false);
        return;
      }
      const [id, soldiers, state, isTraining, pending] = values, crossing = crossingText(values);
      const changed = id !== current, posture = states[state] ?? 'idle';
      current = id;
      training = isTraining === 1;
      renderMode(trainers.has(id) ? 'trainer' : 'army');
      renderFields({
        'captain-panel': { hidden: false, 'data-captain': id, 'data-state': posture },
        'captain-chain': { innerHTML: chainMarkup([['Vassal', 'King'], ['Marshal', 'Marshal'], ['Captain', 'Captain']]) },
        'captain-marching': { 'aria-current': posture === 'marching' },
        'captain-fighting': { 'aria-current': posture === 'fighting' },
        'captain-army': { textContent: `${soldiers} soldiers` },
        'captain-crossing': { hidden: !crossing, textContent: crossing },
        'captain-train': { 'aria-pressed': training, textContent: training ? 'Stop training' : 'Train' },
        'captain-train-note': { textContent: training
          ? `Training company vacancies (${pending} queued)`
          : 'Idle · press Train to fill company vacancies' },
      });
      const signature = `${id}:${values.slice(15).join(',')}`;
      if (signature !== roster) {
        roster = signature;
        const companies = [];
        for (let n = 0; n < Math.min(11, values[15]); n++) {
          const [leader, kind, size, status] = values.slice(16 + n * 4, 20 + n * 4);
          companies.push(`<li data-leader="${leader}">${companyIcon(kind)}<span>${COMPANIES[kind]} <b>${size}/${COMPANY_CAPACITY[kind]}</b><small>${states[status]}</small></span></li>`);
        }
        renderFields({ 'captain-companies': { innerHTML: companies.join('') || '<li>No companies yet</li>' } });
      }
      mix.forEach((control, role) => control.sync(values[5 + role], changed));
    },
  };
}
