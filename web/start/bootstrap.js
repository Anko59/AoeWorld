import { gameModule } from '/start/loading/module.js';
import { initButtonTooltips } from '/interface/controls/tooltip.js';
import { initInterface } from '/interface/hud.js';
import { initNavigation } from '/navigation.js';
import { initStartSequence } from '/start/sequence.js';
import { initMapJobs } from '/map-jobs.js';
import { initSkirmish } from '/start/skirmish.js';
import { initCivilisations } from '/start/civilisations.js';
import { initLevels } from '/start/setup/levels.js';
import { initSaves } from '/start/saves.js';
import { initDevTools } from '/dev/tools.js';
import { checkDrawing } from '/health/drawing.js';
import { spectating } from '/interface/spectate/panel.js';
const clientHealth = window.aoeClientHealth;
initDevTools();
checkDrawing(document.getElementById('drawing-notice'));
initButtonTooltips();
initInterface();
initNavigation();
const readJson = async response => {
  if (!response.ok) throw new Error(await response.text());
  return response.json();
};
const tokenHeaders = () => {
  const token = localStorage.getItem('aoeworld.resume-token');
  if (!/^[0-9a-f]{48}$/i.test(token || '')) throw new Error('Connect to your world before preparing a map.');
  return { 'X-AoeWorld-Controller-Token': token };
};
const sequence = initStartSequence({ readJson, start: request => jobs.start(request),
  cancel: () => (skirmish.running() ? skirmish.cancel() : jobs.cancel()) });
const civilisations = initCivilisations(readJson);
const levels = initLevels();
const skirmish = initSkirmish({ readJson, tokenHeaders,
  onStatus: value => { sequence.cancelable(!['ready', 'cancelled'].includes(value.phase)); sequence.match(value); } });
const menu = sequence.menu;
// A spectator who leaves ends nothing, also in a browser that holds the person's
// token: there `menu` keeps the next page from returning to the running match.
sequence.menu = () => {
  if (spectating()) { location.assign('/?skipIntro=1&menu=1'); return; }
  skirmish.stop();
  menu();
};
window.aoeStart = sequence;
initSaves({ readJson, tokenHeaders, sequence, skirmish });
// A reload during a running skirmish resumes it (web/start/README.md).
skirmish.status().then(value => {
  sequence.aiAvailable(value.ai_available, value.max_opponents);
  levels.available(value.levels, value.usual_level, value.mix);
  sequence.resume(value);
})
  .catch(() => { sequence.aiAvailable(false); sequence.resume(null); });
const jobs = initMapJobs({ readJson, tokenHeaders,
  activate: async hash => {
    const opponents = sequence.opponents();
    const seats = await civilisations.selection(opponents);
    if (opponents > 0 || seats) {
      return skirmish.run(hash, opponents, undefined, seats, levels.selection(opponents));
    }
  },
  onStart: sequence.begin, onProgress: sequence.progress, onActivated: sequence.activated,
  onError: sequence.error, onSettled: () => { sequence.recover(jobs.pending()); sequence.settled(); },
  onCancelable: sequence.cancelable, onCancelled: sequence.cancelled,
  onRecovering: value => sequence.recover(jobs.pending(), value) });
sequence.recover(jobs.pending());
// Welcome stores the controller token before publishing readiness. Observe the
// stable playground because renderer fallback can replace the scene canvas.
const playground = document.getElementById('playground');
const recoveryObserver = new MutationObserver(recoverWhenReady);
function recoverWhenReady() {
  if (playground.dataset.controllerReady !== 'true') return;
  recoveryObserver.disconnect();
  jobs.recover();
}
recoveryObserver.observe(playground, { attributes: true, attributeFilter: ['data-controller-ready'] });
recoverWhenReady();
// The cinematic owns presentation until it finishes or is skipped. Starting
// GPU uploads behind it can trigger recovery and replace the entry document.
const cinematicFinished = sequence.resumeDecided.then(() => new Promise(resolve => {
  const ready = () => {
    if (document.body.dataset.startState === 'intro') return;
    observer.disconnect();
    resolve();
  };
  const observer = new MutationObserver(ready);
  observer.observe(document.body, { attributes: true, attributeFilter: ['data-start-state'] });
  ready();
}));
cinematicFinished.then(async () => {
  if (!clientHealth.start()) return;
  const { default: init } = await import('/pkg/aoe_client.js');
  await init({ module_or_path: await gameModule });
}).catch(error => {
  clientHealth.fail('startup', error);
  sequence.error('The game could not connect. Reload the page to try again.');
});
