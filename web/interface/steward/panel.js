import { attribute, set } from '/interface/dom/update.js';
import { byId, mountPanel, renderFields } from '/interface/menu/render.js';
import { sliders } from '/interface/menu/slider.js';
import { updateButtonTooltip } from '/interface/controls/tooltip.js';
import { reportRole } from '/interface/menu/roles.js';
import { reportManager } from '/interface/hierarchy/mount.js';
import { stewardManager } from '/interface/hierarchy/sources.js';
import { medallion } from '/interface/hierarchy/medallion.js';
import { entityIcon } from '/interface/ui-art.js';

const send = code => window.aoeBuildings?.command?.(18, code);
// Rust projects the server's boundary segments onto the detailed terrain.
export function initSteward() {
  const ns = 'http://www.w3.org/2000/svg';
  const layer = document.createElementNS(ns, 'svg');
  layer.id = 'steward-domain';
  layer.setAttribute('aria-label', 'Steward and Vassal walking zones');
  layer.style.cssText = 'position:fixed;inset:0;width:100%;height:100%;pointer-events:none;z-index:2;overflow:hidden;display:none';
  document.body.append(layer);
  const outlines = [];
  function outline(i) {
    if (!outlines[i]) {
      const node = document.createElementNS(ns, 'path');
      node.setAttribute('fill', 'none');
      node.setAttribute('vector-effect', 'non-scaling-stroke');
      layer.append(node);
      outlines[i] = { node, path: '' };
    }
    return outlines[i];
  }
  mountPanel('steward-status');
  const controls = mountPanel('steward-controls', `
    <label><input id="steward-training" type="checkbox">Train villagers and fishing ships</label>
    <div class="steward-actions"><button type="button" data-open-reserve>Reserve</button>
    <button id="steward-dismiss" type="button" title="Kill idle own villagers in this territory that no Steward manages">Dismiss idle villagers</button></div>
  `);
  const fields = ['Food weight', 'Wood weight', 'Gold weight', 'Stone weight', 'Villager cap']
    .map((label, i) => ({ label, id: `steward-setting-${i}` }));
  const weights = sliders(controls, fields);
  const toggle = byId('steward-training');
  let signature = '', confirmed = [], pending, crews = [];
  controls.addEventListener('change', () => {
    // Restore the last confirmed weights when a change would leave no active resource.
    if (weights.slice(0, 4).every(control => Number(control.input.value) === 0)) {
      confirmed.forEach((value, i) => weights[i].sync(value, true));
    } else {
      pending = { id: signature.split(',')[0], values: window.aoeSteward.settings().join(','), at: performance.now() };
      send(0);
    }
  });
  byId('steward-dismiss').addEventListener('click', () => send(1));
  // The command grid's Focus and Training orders set the sliders and send them.
  const roleState = training => ({
    training,
    focus: chosen => {
      chosen.forEach((value, i) => weights[i].sync(value, true));
      controls.dispatchEvent(new Event('change'));
    },
    toggle: () => {
      toggle.checked = !toggle.checked;
      controls.dispatchEvent(new Event('change'));
    },
  });
  window.aoeSteward = {
    card(values) { crews = Array.from(values); },
    settings() { return Uint8Array.from([...weights.map(control => control.input.value), Number(toggle.checked)]); },
    update(values, label, settings) {
      const carded = label.startsWith('Steward domain active');
      reportManager('Steward', carded ? stewardManager(label, settings, crews) : null);
      reportRole('Steward', settings.length ? roleState(settings[6] === 1) : null);
      renderFields({
        // The manager card shows an active Steward in Overview; card.css hides this line there only.
        'steward-status': { hidden: !label, 'data-carded': carded, textContent: label, title: label },
        'steward-controls': { hidden: !settings.length },
      });
      const next = settings.join(',');
      // Each order comes back a few frames later, so an echo of an earlier one
      // can arrive after a newer edit. Until the last order's own echo (or,
      // if the server refused it, for 3 s), the controls keep the player's values.
      if (pending && (String(settings[0]) !== pending.id || settings.slice(1).join(',') === pending.values
        || performance.now() - pending.at > 3000)) pending = undefined;
      if (pending) return updateDomain(values);
      if (next !== signature && settings.length === 7) {
        confirmed = Array.from(settings.slice(1, 5));
        weights.forEach((control, i) => control.sync(settings[i + 1], true));
        set(toggle, 'checked', settings[6] === 1);
      }
      signature = next;
      updateDomain(values, settings.length > 0);
    },
  };
  function updateDomain(values, active) {
    const count = values[0] ?? 0;
    set(layer.style, 'display', count ? 'block' : 'none');
    attribute(layer, 'data-count', count);
    attribute(layer, 'data-active', active);
    let at = 1;
    for (let i = 0; i < count; i++) {
      const vassal = values[at++] === 1, selected = values[at++] === 1, n = values[at++];
      const r = outline(i);
      set(r.node.style, 'display', '');
      attribute(r.node, 'stroke', vassal ? '#df9dff' : '#eac24d');
      attribute(r.node, 'stroke-width', selected ? '2.5' : '1.5');
      attribute(r.node, 'data-office', vassal ? 'vassal' : 'steward');
      attribute(r.node, 'data-selected', selected);
      const segments = [];
      for (let k = 0; k < n; k++, at += 4) {
        segments.push(`M${values[at]},${values[at + 1]}L${values[at + 2]},${values[at + 3]}`);
      }
      const next = segments.join('');
      if (next !== r.path) { r.node.setAttribute('d', next); r.path = next; }
    }
    for (const extra of outlines.slice(count)) set(extra.node.style, 'display', 'none');
  }
}

const jobGroups = ['Current', 'Planned', 'Finished'];

export function initVassal() {
  const panel = mountPanel('vassal-panel', `
    <div id="vassal-heading">
      <strong class="vassal-title">Vassal</strong>
      <button type="button" data-open-reserve>Reserve</button>
      <p id="vassal-status" role="status"></p>
      <label id="vassal-chooser" hidden>Vassal <select aria-label="Vassal"></select></label>
    </div>
    <div id="vassal-controls"></div>
    <div id="vassal-activity">
      <ul id="vassal-jobs" aria-label="Vassal jobs"></ul>
      <ul id="vassal-squads" aria-label="Defence squads" hidden></ul>
    </div>`);
  panel.querySelector('.vassal-title').prepend(medallion('Vassal', 28));
  const select = panel.querySelector('select');
  const controls = sliders(byId('vassal-controls'), [
    ['Fortification strength', 'Plan more towers, wall tiles and gates and extend the wall ring farther from the Castle. Age, terrain and exploration affect where defences fit.', 'Fortification'],
    ['Road density', 'Connect more gates and work sites to the Castle. Above 50%, add secondary roads along building entrances. Terrain controls where routes fit.'],
    ['Building speed', 'Raise the limits on shared builders and open foundations. All offices share the realm’s reserve. At 0%, no new foundations start and paid work can still finish.'],
  ].map(([name, hint, label = name], i) => ({ label, name, hint, id: `vassal-setting-${i}`, suffix: '%' })));
  const hints = controls.map(({ input }) => input.getAttribute('aria-description'));
  const effects = controls.map((control, i) => {
    updateButtonTooltip(control.input, hints[i]);
    control.row.removeAttribute('title');
    const effect = document.createElement('p');
    effect.id = `vassal-effect-${i}`;
    effect.className = 'vassal-effect';
    return effect;
  });
  controls.forEach((control, i) => control.row.after(effects[i]));
  const details = Object.assign(document.createElement('div'), { id: 'vassal-job-details', hidden: true });
  details.setAttribute('role', 'tooltip');
  document.body.append(details);
  const list = byId('vassal-jobs');
  const squadList = byId('vassal-squads');
  list.addEventListener('click', event => {
    const target = event.target.closest('button[data-job]');
    if (!target) return;
    const { x, y } = target.dataset;
    window.aoeNavigation?.views?.go(Number(x) + .5, Number(y) + .5);
  });
  let current, signature, roster, hovered, focused, pending, synced;
  const showDetails = () => {
    const row = hovered ?? focused;
    details.hidden = panel.hidden || !row?.dataset.details;
    if (details.hidden) return;
    const box = panel.getBoundingClientRect();
    details.style.right = `${innerWidth - box.right}px`;
    details.style.bottom = `${innerHeight - box.top + 6}px`;
    details.textContent = row.dataset.details;
  };
  const rows = jobGroups.map(group => {
    const row = document.createElement('li');
    row.dataset.jobs = group.toLowerCase();
    row.tabIndex = 0;
    row.addEventListener('pointerenter', () => { hovered = row; showDetails(); });
    row.addEventListener('pointerleave', () => { hovered = undefined; showDetails(); });
    row.addEventListener('focusin', () => { focused = row; showDetails(); });
    row.addEventListener('focusout', () => { focused = undefined; showDetails(); });
    list.append(row);
    return row;
  });
  const settings = () => Uint8Array.from(controls.map(control => control.input.value));
  for (const { input } of controls) {
    input.addEventListener('change', () => {
      if (Number(select.value) !== current) return;
      pending = { values: settings().join(','), at: performance.now() };
      send(2);
    });
  }
  window.aoeVassal = {
    selected() { return panel.hidden ? 0 : Number(select.value); },
    settings,
    update(values, label, jobs = '', squads = '', effectText = '') {
      renderFields({ 'vassal-panel': { hidden: !values.length } });
      if (!values.length) {
        current = signature = hovered = focused = pending = synced = undefined;
        details.hidden = true;
        return;
      }
      const [id, alert, ...rest] = values;
      const counts = rest.slice(0, 3), tuning = rest.slice(3, 6), occupants = rest.slice(6);
      const next = occupants.join(',');
      if (roster !== next) {
        roster = next;
        select.replaceChildren(...occupants.map((id, i) => new Option(String(i + 1), String(id))));
      }
      renderFields({ 'vassal-chooser': { hidden: occupants.length <= 1 } });
      if (select.value !== String(id)) select.value = String(id);
      const actual = `${id}:${tuning}`;
      if (pending && (id !== current || tuning.join(',') === pending.values
        || performance.now() - pending.at > 3000)) pending = synced = undefined;
      if (!pending && actual !== synced) {
        controls.forEach((control, i) => control.sync(tuning[i], true));
        synced = actual;
      }
      current = id;
      const key = `${id}:${alert}:${label}:${counts}:${jobs}:${squads}:${effectText}`;
      if (signature === key) return;
      signature = key;
      renderFields({
        'vassal-panel': { 'data-alert': alert === 1 },
        'vassal-status': { textContent: label },
      });
      const effectLines = effectText.split('\n');
      controls.forEach(({ input }, i) => {
        const text = effectLines[i] || '';
        set(effects[i], 'textContent', text);
        updateButtonTooltip(input, text ? `${hints[i]}\n${text}` : hints[i]);
      });
      const lines = jobs.split('\n');
      rows.forEach((row, i) => {
        const line = lines[i] || '';
        if (row.dataset.line === line && row.dataset.count === String(counts[i])) return;
        row.dataset.line = line;
        row.dataset.count = counts[i];
        const entries = line.split('\t').filter(Boolean);
        const count = counts[i] || 0;
        const heading = `${jobGroups[i]} ${count}`;
        const total = document.createElement('b');
        total.textContent = count >= 10_000 ? `${jobGroups[i]} ${Math.floor(count / 1000)}k+` : heading;
        row.replaceChildren(total);
        const names = entries.map(entry => entry.replace(/([a-z])([A-Z])/g, '$1 $2'));
        for (const entry of entries) {
          // jobs_text supplies the tile of each recent work, including finished sites.
          const place = / at (-?\d+), (-?\d+)$/.exec(entry);
          const token = document.createElement(place ? 'button' : 'span');
          if (place) {
            token.type = 'button';
            token.dataset.x = place[1];
            token.dataset.y = place[2];
            token.setAttribute('aria-label', 'Show ' + entry + ' on the map');
          }
          token.className = 'vassal-job';
          token.dataset.job = entry;
          token.innerHTML = entityIcon(entry.split(' at ')[0]);
          row.append(token);
        }
        row.dataset.details = names.length ? [heading, ...names].join('\n') : '';
        row.setAttribute('aria-label', [heading, ...names].join(', '));
      });
      renderFields({ 'vassal-squads': { hidden: squads.length === 0 } });
      squadList.replaceChildren(...squads.split('\n').filter(Boolean).map(text => {
        const row = document.createElement('li');
        row.title = row.ariaLabel = text;
        row.textContent = text.replace(/^(\w{1,3})\w* · /, '$1 ').replace(/ (attack|mov|hold)\w*/g, ' $1');
        return row;
      }));
      showDetails();
    },
  };
}
