import { colours, views } from './views.js';
import { createCinematic } from './cinematic.js';
import { menuImage } from './art.js';
import { createLoadingArt } from './loading-art.js';
import { createLoadingBar } from './loading-bar.js';
import { createWorldPicker, isWholeWorld } from './world-picker.js';
import { createMapEstimate } from './map-estimate.js';

const introKey = 'aoeworld.intro-seen';
const colourKey = 'aoeworld.player-colour';
const setupKey = 'aoeworld.skirmish-map';
const opponentsKey = 'aoeworld.skirmish-opponents';
const tips = [
  'Use the minimap to find your way across the landscape.',
  'Select your unit, then right-click on land to give a move order.',
  'Press M to unfold the whole map. Press Home to return to your horse.',
  'Hold Shift while using the arrow keys to travel across the map faster.',
  'A larger compression brings more of the real world into a smaller battlefield.',
];
const phaseNames = {
  queued: 'Waiting to prepare your map', acquiring_sources: 'Gathering landscape sources',
  downloading_source: 'Downloading a landscape source', preparing_source: 'Preparing the landscape',
  preparing_detailed: 'Preparing regional elevation', building_pyramids: 'Building terrain detail',
  verifying_package: 'Checking the prepared landscape', building_navigation: 'Mapping where your units can walk',
  generating: 'Creating your landscape',
};
// Match phases (GET /skirmish): each count is the server's own.
const matchPhases = {
  opening_map: 'Opening the prepared map', placing_villages: 'Placing every village',
  starting_ai: 'Starting the AI players', connecting_ai: 'AI players taking their seats',
  ready: 'Every AI player is in the game',
};
// The map job's coarse `stage` when it carries no finer progress phase.
const jobStages = { queued: 'queued', preparing_overview: 'preparing_sources', preparing_detailed: 'preparing_sources',
  building_fallback_package: 'publishing_package' };
const getSaved = key => { try { return sessionStorage.getItem(key); } catch { return null; } };
const getToken = () => { try { return localStorage.getItem('aoeworld.resume-token'); } catch { return null; } };
const save = (key, value) => { try { sessionStorage.setItem(key, value); } catch { /* Memory remains usable. */ } };

export function initStartSequence({ readJson, start, cancel }) {
  const root = document.getElementById('start-sequence');
  // The screen a renderer restart left (the client's recovery.js sets the mark).
  const restarted = /(?:^#|&)restart=(menu|setup)(?:&|$)/.exec(location.hash)?.[1];
  const direct = new URLSearchParams(location.search).get('play') === '1'
    || !restarted && /(?:^#|&)\s*(?:x|y|zoom|renderer)=/.test(location.hash);
  const el = id => document.getElementById(id);
  function gameColour(name) {
    const selected = colours.find(([value]) => value === name) ?? colours[0];
    document.documentElement.style.setProperty('--player-colour', selected[1]);
    el('playground').dataset.playerColour = selected[0];
    el('minimap-primary').setAttribute('fill', selected[1]);
    save(colourKey, selected[0]);
    return selected;
  }
  if (direct) {
    // Camera/capture entry does not construct or download the menu artwork.
    root.hidden = true;
    document.body.dataset.startState = 'game';
    el('playground').inert = false;
    gameColour(getSaved(colourKey));
    const idle = () => {};
    return { resumeDecided: Promise.resolve(), menu() { location.assign('/?skipIntro=1'); }, opponents: () => 0, aiAvailable: idle, resume: idle, match: idle, begin: idle, recover: idle, progress: idle, activated: idle, error: idle, settled: idle, cancelable: idle, cancelled: idle };
  }
  root.innerHTML = views();
  let state = 'intro';
  const cinematic = createCinematic(root, skipIntro);
  const loadingArt = createLoadingArt(el('loading-art'));
  const bar = createLoadingBar({ bar: el('loading-progress'), estimate: el('loading-estimate'), phase: el('loading-phase') });
  let tipTimer;
  let waiting = null;
  let recovery = false;
  let jobRunning = false;
  let prepared = false;
  let skirmishJob = false;
  let canCancel = false;
  // A tab holding a resume token first asks the server for
  // a running match (resume) before choosing the cinematic or the menu.
  // A spectator who left asked for the menu, once: a later reload resumes again.
  const address = new URL(location.href);
  const menuAsked = address.searchParams.get('menu') === '1';
  if (menuAsked) {
    address.searchParams.delete('menu');
    history.replaceState(history.state, '', address);
  }
  let resuming = !menuAsked && /^[0-9a-f]{48}$/i.test(getToken() || '');
  let finishResume = () => {};
  const resumeDecided = resuming
    ? new Promise(resolve => { finishResume = resolve; }) : Promise.resolve();
  const fields = ['start-latitude', 'start-longitude', 'start-size', 'start-scale'];
  const picker = createWorldPicker(el, estimateMap);
  const renderEstimate = createMapEstimate(el, readJson, picker);

  function show(next) {
    state = next;
    root.dataset.state = next;
    document.body.dataset.startState = next;
    el('playground').inert = next !== 'game';
    for (const [id, name] of [['entry-intro', 'intro'], ['main-menu', 'menu'], ['skirmish-setup', 'setup'], ['load-menu', 'load'], ['loading-screen', 'loading']]) {
      el(id).hidden = next !== name;
    }
    root.hidden = next === 'game';
    if (next !== 'loading') { loadingArt.stop(); bar.stop(); }
    if (next === 'menu') {
      // A fresh random painting on every visit; the bundled one stays if unavailable.
      const menu = el('main-menu');
      menu.classList.add('art-pending');
      // Do not hold the menu back for a slow image: after 1.5 s show the bundled
      // painting and swap the random one in when it arrives.
      const release = setTimeout(() => menu.classList.remove('art-pending'), 1500);
      menuImage().then(url => {
        clearTimeout(release);
        if (url) menu.style.setProperty('--menu-art', `url('${url}')`);
        else menu.style.removeProperty('--menu-art');
        menu.classList.remove('art-pending');
      });
      el('single-player').focus();
      // Enabled while the server lets its match be watched (docs/spectator.md).
      el('watch-game').disabled = true;
      fetch('/spectate').then(response => { el('watch-game').disabled = !response.ok; }, () => {});
    }
    if (next === 'game') el('scene').focus();
  }
  function applyColour(name) {
    const [selected] = gameColour(name);
    const radio = root.querySelector(`input[value="${selected}"]`);
    radio.checked = true;
    el('colour-name').textContent = selected[0].toUpperCase() + selected.slice(1);
  }
  applyColour(getSaved(colourKey));
  for (const radio of root.querySelectorAll('input[name="player-colour"]')) {
    radio.addEventListener('change', () => applyColour(radio.value));
  }
  try {
    const saved = JSON.parse(getSaved(setupKey));
    if (Array.isArray(saved) && saved.length === 4 && saved.every(value => typeof value === 'string')) {
      picker.place(...saved.slice(0, 3).map(Number));
      el('start-scale').value = saved[3];
    }
  } catch { /* Invalid saved setup uses the default. */ }
  // A `#map=<latitude>,<longitude>` fragment centres the map (showcase and shared links).
  // A renderer restart writes its comma as %2C.
  const placeFromFragment = () => {
    const at = /(?:^#|&)map=(-?\d+(?:\.\d+)?)(?:,|%2C)(-?\d+(?:\.\d+)?)/i.exec(location.hash);
    if (at) picker.place(Number(at[1]), Number(at[2]), Number(el('start-size').value) || 480);
  };
  placeFromFragment();
  addEventListener('hashchange', placeFromFragment);

  picker.fit();
  const savedOpponents = getSaved(opponentsKey);
  const opponentInput = el('start-opponents');
  if (/^\d+$/.test(savedOpponents || '') && Number(savedOpponents) <= Number(opponentInput.max)) {
    opponentInput.value = savedOpponents;
  }
  el('start-opponents').addEventListener('input', () => {
    save(opponentsKey, el('start-opponents').value);
    estimateMap();
  });
  const opponents = () => (el('start-opponents').disabled ? 0 : Number(el('start-opponents').value));
  const opponentLabel = () => (opponents() ? ` · ${opponents()} AI opponent${opponents() === 1 ? '' : 's'}` : '');

  function syncRequest() {
    if (!el('skirmish-form').checkValidity()) throw new Error('Choose a map size, compression and opponent count within the input limits.');
    const [latitude, longitude, size, scale] = fields.map(id => Number(el(id).value));
    return { schema_version: 1, center_latitude_e7: Math.round(latitude * 1e7),
      center_longitude_e7: Math.round(longitude * 1e7), requested_side_meters: Math.round(size * 1000),
      compression: { numerator: Number.isInteger(scale) ? scale : Math.round(scale * 1000), denominator: Number.isInteger(scale) ? 1 : 1000 },
      year_ce: 600, seed: 1, reconstruction_profile: 'circa600_v1', preparation: 'automatic', hydrology_mode: 'automatic' };
  }

  function locationName() {
    if (isWholeWorld(Number(el('start-size').value) * 1000)) {
      el('chosen-location').textContent = 'Whole world';
      return 'Whole world';
    }
    el('chosen-location').textContent = 'Custom location';
    return `${el(fields[0]).value}°, ${el(fields[1]).value}°`;
  }
  function estimateMap() {
    locationName();
    save(setupKey, JSON.stringify(fields.map(id => el(id).value)));
    try { renderEstimate(syncRequest(), opponents()); }
    catch (error) { renderEstimate(null, 0, error.message); }
  }
  el('start-scale').addEventListener('input', estimateMap);
  el('start-size').addEventListener('change', () => {
    const [lat, lon, size] = fields.map(id => Number(el(id).value));
    if (isWholeWorld(size * 1000)) el('start-scale').value = '240';
    picker.place(lat, lon, size);
    estimateMap();
  });
  const openSetup = () => { show('setup'); estimateMap(); };
  el('single-player').addEventListener('click', openSetup);
  el('setup-back').addEventListener('click', () => show('menu'));
  el('watch-game').addEventListener('click', () => location.assign('/?play=1&spectate=1'));
  function startReady() {
    const connected = el('playground').dataset.controllerReady === 'true';
    const seated = /^[0-9a-f]{48}$/i.test(getToken() || '');
    el('start-game').disabled = !connected || !seated || jobRunning;
    el('start-game').firstChild.textContent = recovery ? 'Resume map preparation ' : 'Start Game ';
    el('setup-status').textContent = connected
      ? recovery ? 'Your saved request will resume safely.' : 'Your world, your starting place.'
      : el('connection').textContent.includes('disconnected')
        ? 'Connection lost. Reload this page to reconnect.' : 'Connecting to your world…';
  }
  el('skirmish-form').addEventListener('submit', event => {
    event.preventDefault();
    try {
      start(syncRequest());
      // Resume adopts a retained job even when it is already polling.
      begin();
    } catch (error) { el('setup-status').textContent = error.message; }
  });
  // `key` is the progress-model stage; label and counts are the server's own.
  function progress(key, completed, total, label) {
    if (!bar.active()) bar.begin(loadRequest());
    bar.update(key, completed, total, label);
  }
  function loadRequest() {
    return { size: Number(el('start-size').value) || 480, compression: Number(el('start-scale').value) || 30, opponents: opponents(),
      signature: fields.map(id => el(id).value).join('|') };
  }
  function begin() {
    // Only setup starts map preparation.
    if (state !== 'setup') return;
    skirmishJob = true;
    jobRunning = true;
    prepared = false;
    waiting = null;
    cinematic.stop();
    clearInterval(tipTimer);
    el('loading-error').hidden = el('loading-back').hidden = true;
    el('loading-cancel').hidden = false;
    el('loading-cancel').disabled = !canCancel;
    el('loading-screen').classList.remove('has-error');
    el('loading-progress').hidden = false;
    el('loading-estimate').hidden = false;
    el('loading-title').textContent = 'Preparing your landscape';
    el('loading-location').textContent = `${locationName()} · ${el('start-size').value} km square${opponentLabel()}`;
    show('loading');
    loadingArt.start();
    bar.begin({ ...loadRequest(), record: !recovery });
    progress('queued', null, null, recovery ? 'Resuming your map preparation…' : 'Submitting your map request…');
    let tip = 0;
    el('loading-tip').textContent = tips[0];
    tipTimer = setInterval(() => { el('loading-tip').textContent = tips[++tip % tips.length]; }, 6000);
  }
  function error(message, resumable = false) {
    recovery = resumable;
    if (!skirmishJob) { startReady(); return; }
    waiting = null;
    jobRunning = false;
    clearInterval(tipTimer);
    show('loading');
    el('loading-title').textContent = 'Your world needs another moment';
    const explanation = /starting-location search limit/i.test(message)
      ? 'The game could not find a safe starting place in this landscape. Try another location, or return when terrain sources are available.'
      : /Failed to fetch|NetworkError|Load failed/i.test(message)
        ? 'The map service could not be reached. Check your connection, then try again.' : message;
    el('loading-error').textContent = `We couldn't open your landscape. ${explanation}`;
    el('loading-error').hidden = el('loading-back').hidden = false;
    el('loading-cancel').hidden = true;
    el('loading-screen').classList.add('has-error');
    el('loading-progress').hidden = true;
    el('loading-estimate').hidden = true;
    bar.stop();
    el('loading-phase').textContent = 'Return to setup to try again.';
    el('loading-back').focus();
    startReady();
  }
  function checkTerrain() {
    startReady();
    if (!waiting) return;
    const scene = el('scene');
    const minimap = el('minimap');
    const sameMap = minimap.dataset.mapHash === waiting.hash;
    const terrain = sameMap && scene.dataset.viewPainted === 'true' && Number(scene.dataset.frame) > 0 && scene.dataset.chunksPending === '0'
      && scene.dataset.chunksFailed === '0' && scene.dataset.frame !== waiting.frame;
    const pending = sameMap ? Number(scene.dataset.chunksPending) : NaN;
    const failed = sameMap ? Number(scene.dataset.chunksFailed) : 0;
    const connected = el('connection').textContent === 'connected';
    // A ready match remains alive while terrain requests queue or retry. Time
    // spent under CPU pressure is not evidence that the map has failed.
    const phase = !connected ? 'Reconnecting to your game…'
      : failed > 0 ? 'Opening terrain · retrying terrain requests'
        : Number.isSafeInteger(pending) && pending > 0
          ? `Opening terrain · ${pending.toLocaleString()} chunks remaining`
          : 'Opening terrain · waiting for the first landscape';
    // The strategic raster is optional presentation. Its background request
    // and retries must never keep a complete, connected landscape covered.
    if (Number.isSafeInteger(pending) && pending > waiting.maxPending) waiting.maxPending = pending;
    progress('opening_terrain', Number.isSafeInteger(pending) && waiting.maxPending > 0 ? waiting.maxPending - pending : null,
      waiting.maxPending > 0 ? waiting.maxPending : null,
      terrain && connected ? 'Your landscape is ready' : phase);
    if (terrain && connected) {
      const primary = el('minimap-primary');
      const camera = [Number(minimap.dataset.cameraX), Number(minimap.dataset.cameraY)];
      if (!camera.every(Number.isFinite)) return;
      // The first snapshot focuses the town. A dead or garrisoned scout has
      // no map position, even if a previous marker left coordinates behind.
      const visibility = primary.getAttribute('visibility');
      // Before the first snapshot the marker is hidden too: wait for the town focus.
      if (visibility === 'hidden' && scene.dataset.townFocused !== 'true') return;
      if (visibility !== 'hidden') {
        const start = [Number(primary.getAttribute('cx')) * Number(minimap.dataset.worldWidth) / 256,
          Number(primary.getAttribute('cy')) * Number(minimap.dataset.worldHeight) / 256];
        if (visibility !== 'visible' || !start.every(Number.isFinite)) return;
        if (!waiting.centered && Math.hypot(camera[0] - start[0], camera[1] - start[1]) > 0.01) {
          waiting.centered = true;
          waiting.frame = scene.dataset.frame;
          el('recenter').click();
          return;
        }
      }
      if (waiting.resumed) window.aoeNavigation?.strategic?.skipReveal?.();
      waiting = null;
      jobRunning = false;
      prepared = false;
      skirmishJob = false;
      bar.finish();
      clearInterval(tipTimer);
      el('playground').inert = false;
      document.body.dataset.startState = 'game';
      root.classList.add('entering-game');
      setTimeout(() => { show('game'); root.classList.remove('entering-game'); }, 650);
    }
  }
  const observer = new MutationObserver(checkTerrain);
  observer.observe(el('playground'), { subtree: true, attributes: true, attributeFilter: ['data-controller-ready', 'data-chunks-pending', 'data-chunks-failed', 'data-frame', 'data-view-painted', 'data-town-focused'] });
  observer.observe(el('minimap'), { attributes: true, attributeFilter: ['data-map-hash'] });
  observer.observe(el('connection'), { childList: true, subtree: true, characterData: true });
  function returnToSetup() {
    skirmishJob = false;
    waiting = null;
    jobRunning = prepared = false;
    clearInterval(tipTimer);
    show('setup');
    estimateMap();
    startReady();
  }
  el('loading-back').addEventListener('click', returnToSetup);
  el('loading-cancel').addEventListener('click', async () => {
    el('loading-error').hidden = true;
    try { await cancel(); }
    catch (error) {
      if (!skirmishJob) return;
      el('loading-error').textContent = error.message || 'Unable to cancel map creation. Try again.';
      el('loading-error').hidden = false;
    }
  });

  function skipIntro() {
    if (state !== 'intro') return;
    cinematic.stop();
    save(introKey, '1');
    show('menu');
  }
  document.addEventListener('keydown', event => {
    if (state === 'game' || (state === 'setup' && event.target === el('world-picker'))) return;
    if (state === 'intro') { event.preventDefault(); skipIntro(); }
    event.stopImmediatePropagation();
  }, true);
  root.addEventListener('pointerdown', event => {
    if (state === 'intro') { event.preventDefault(); event.stopPropagation(); skipIntro(); }
  });
  el('skip-cinematic').addEventListener('click', skipIntro);
  function entry() {
    if (restarted === 'setup') openSetup();
    else if (restarted || getSaved(introKey) || new URLSearchParams(location.search).get('skipIntro') === '1') show('menu');
    else {
      show('intro');
      save(introKey, '1');
      cinematic.start();
    }
  }
  function loadingScreen(title, phase) {
    clearInterval(tipTimer);
    el('loading-error').hidden = el('loading-back').hidden = el('loading-cancel').hidden = true;
    el('loading-screen').classList.remove('has-error');
    el('loading-progress').hidden = false;
    el('loading-estimate').hidden = false;
    el('loading-title').textContent = title;
    show('loading');
    loadingArt.start();
    bar.begin({ ...loadRequest(), record: false });
    progress('queued', null, null, phase);
    let tip = 0;
    el('loading-tip').textContent = tips[0];
    tipTimer = setInterval(() => { el('loading-tip').textContent = tips[++tip % tips.length]; }, 6000);
  }
  if (resuming) loadingScreen('Returning to your game', 'Looking for your running match…');
  else entry();
  locationName();
  startReady();
  return {
    resumeDecided,
    loadingReport: () => bar.report(),
    menu() { show('menu'); },
    showLoad() { show('load'); },
    // Resume a saved game through the loading screen; `run` starts it and
    // resolves to an activation once every AI player is back.
    async loadSaved(card, run) {
      skirmishJob = jobRunning = true;
      prepared = false;
      waiting = null;
      cinematic.stop();
      clearInterval(tipTimer);
      el('loading-error').hidden = el('loading-back').hidden = true;
      el('loading-cancel').hidden = false;
      el('loading-cancel').disabled = !canCancel;
      el('loading-screen').classList.remove('has-error');
      el('loading-progress').hidden = false;
      el('loading-title').textContent = 'Resuming your saved game';
      el('loading-location').textContent = `${card.name} · ${card.opponents} AI opponent${card.opponents === 1 ? '' : 's'}`;
      progress(null, null, 'Reading your saved game…');
      show('loading');
      loadingArt.start();
      try {
        const value = await run();
        if (value === null) { returnToSetup(); show('menu'); return; }
        this.activated(value, true);
      } catch (failure) { error(failure.message); }
    },
    opponents,
    aiAvailable(available, max) {
      const input = el('start-opponents');
      input.disabled = !available;
      if (!available) input.value = '0';
      if (Number.isInteger(max)) input.max = String(max);
      if (input.validity.rangeOverflow) input.value = input.defaultValue;
      el('opponents-note').textContent = available ? 'AI players, standard start' : 'need make dev: you play alone';
      if (state === 'setup') estimateMap();
    },
    // GET /skirmish on load: a ready match reopens through the terrain wait.
    resume(status) {
      if (!resuming) return;
      resuming = false;
      // Continuations run after this decision has updated the entry state.
      finishResume();
      if (status?.phase !== 'ready' || typeof status.content_hash !== 'string') { entry(); return; }
      skirmishJob = jobRunning = prepared = true;
      const rivals = status.opponents ? ` · ${status.opponents} AI opponent${status.opponents === 1 ? '' : 's'}` : '';
      el('loading-location').textContent = `${locationName()} · ${el('start-size').value} km square${rivals}`;
      waiting = { hash: status.content_hash, frame: el('scene').dataset.frame, centered: false, resumed: true, maxPending: 0 };
      checkTerrain();
    },
    match(status) {
      if (!skirmishJob) return;
      el('loading-title').textContent = 'Gathering your rivals';
      el('loading-cancel').hidden = status.phase === 'ready';
      const { completed, total, unit } = status;
      const counts = Number.isSafeInteger(completed) && Number.isSafeInteger(total) && total > 0
        ? ` · ${completed.toLocaleString()} / ${total.toLocaleString()} ${unit}` : '';
      progress(status.phase === 'ready' ? 'opening_terrain' : status.phase, completed, total, (matchPhases[status.phase] ?? 'Preparing the match') + counts);
    },
    begin,
    recover(value, active = false) { recovery = value; jobRunning = active; startReady(); },
    progress(job) {
      if (!skirmishJob) return;
      const request = job.request;
      if (request && request.compression?.denominator > 0) {
        const values = [request.center_latitude_e7 / 1e7, request.center_longitude_e7 / 1e7,
          request.requested_side_meters / 1000, request.compression.numerator / request.compression.denominator];
        if (values.every(Number.isFinite)) {
          picker.place(...values.slice(0, 3));
          el('start-scale').value = String(values[3]);
          el('loading-location').textContent = `${locationName()} · ${el('start-size').value} km square${opponentLabel()}`;
        }
      }
      if (['completed', 'failed', 'cancelled'].includes(job.state)) {
        el('loading-cancel').hidden = true;
        if (job.state === 'completed') bar.update('activating', null, null, 'Opening your world');
        return;
      }
      const phase = job.progress?.phase || job.stage || 'queued';
      const title = phaseNames[phase] ?? phase.replaceAll('_', ' ').replace(/^./, letter => letter.toUpperCase());
      const { completed, total, unit } = job.progress ?? {};
      const counts = Number.isSafeInteger(completed) && Number.isSafeInteger(total) && total > 0
        ? ` · ${completed.toLocaleString()} / ${total.toLocaleString()} ${unit || 'steps'}` : '';
      progress(jobStages[phase] ?? phase, completed, total, title + counts);
    },
    activated(value, resumed = false) {
      if (!skirmishJob) return;
      recovery = false;
      prepared = true;
      if (!value.start_available) { error(value.message || 'This location has no suitable land start. Choose another place.'); return; }
      waiting = { hash: value.content_hash, frame: el('scene').dataset.frame, centered: false, resumed, maxPending: 0 };
      el('loading-title').textContent = 'Opening your world';
      el('reconnect').click();
      checkTerrain();
    },
    error,
    cancelable(value) { canCancel = value; el('loading-cancel').disabled = !value; },
    cancelled() {
      if (!skirmishJob) return;
      recovery = false;
      returnToSetup();
    },
    settled() { if (!prepared) jobRunning = false; startReady(); },
  };
}
