import { alertSound } from '../sound/events.js';
// Herald slips, the chronicle and its bell (#2025). The client hands each new alert of the
// viewer's hierarchy to window.aoeAlerts; Go moves the camera to its place.
import { provinceNamesVersion, provinceWords } from '/navigation/landscape/provinces/names.js';
import { SLIPS, age, createAlerts, title } from './model.js';
import { entityIcon } from '/interface/ui-art.js';
import { ownTitle } from '/interface/hierarchy/civ-titles.js';

const TABS = [['all', 'All'], ['army', 'Army'], ['towns', 'Towns'], ['council', 'Council'], ['system', 'System']];
const LEAVE_MS = 2_000; // the fade in feed.css lasts as long
const BELL = '<svg viewBox="0 0 40 40" aria-hidden="true"><path d="M20 5c-7 0-11 5-11 12v8l-4 5h30l-4-5v-8c0-7-4-12-11-12z"/><circle cx="20" cy="34" r="4"/></svg>';

const element = (tag, properties = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), properties);
  node.append(...children);
  return node;
};
const portrait = alert => element('span', {
  className: 'alert-portrait',
  innerHTML: entityIcon(({ KingKilled: 'King', KingdomTaken: 'King', TraderWaits: 'Market' })[alert.kind] ?? alert.role ?? 'TownCenter'),
});
// Roles arrive as variant names: HighChaplain is the High Chaplain.
const heading = alert => title(alert, alert.role ? ownTitle(alert.role.replace(/(?<=[a-z])(?=[A-Z])/g, ' ')) : undefined);
// The start screens set a state; only a running match has reports on screen.
const playing = () => (document.body.dataset.startState ?? 'game') === 'game';

export function initAlerts(go) {
  const model = createAlerts();
  let filter = 'all', timer = 0, shown = '', pointed = false;
  const bell = element('button', { id: 'alert-bell', type: 'button', innerHTML: `${BELL}<b hidden></b>` });
  bell.setAttribute('aria-label', 'Chronicle');
  bell.setAttribute('aria-keyshortcuts', 'F10');
  bell.setAttribute('aria-expanded', 'false');
  bell.title = 'Chronicle (F10): every report of your realm';
  const slips = element('div', { id: 'alert-slips' });
  slips.setAttribute('role', 'log');
  slips.onpointerenter = () => { pointed = true; paint(); };
  slips.onpointerleave = () => { pointed = false; };
  slips.setAttribute('aria-label', 'Reports');
  const rows = element('ol');
  const tabs = element('div', { className: 'chronicle-tabs' }, ...TABS.map(([id, label]) => {
    const tab = element('button', { type: 'button', textContent: label, onclick: () => { filter = id; shown = ''; paint(); } });
    tab.dataset.filter = id;
    return tab;
  }));
  const chronicle = element('section', { id: 'chronicle', hidden: true },
    element('header', {}, element('h2', { textContent: 'Chronicle' }),
      element('button', { type: 'button', className: 'chronicle-close', textContent: '✕', title: 'Close (F10)', onclick: () => open(false) })),
    tabs, rows);
  chronicle.setAttribute('aria-label', 'Chronicle');
  (document.querySelector('#top-bar nav') ?? document.body).prepend(bell);
  document.body.append(slips);
  (document.getElementById('side-rail') ?? document.body).append(chronicle);

  const jump = alert => {
    model.see(alert);
    go(alert.place.tile.x + 0.5, alert.place.tile.y + 0.5);
    paint();
  };
  const goButton = alert => element('button', {
    type: 'button', className: 'alert-go', textContent: 'Go',
    onclick: event => { event.stopPropagation(); jump(alert); },
  });
  function card(alert, tag) {
    const node = element(tag, { onclick: () => jump(alert) },
      portrait(alert),
      element('span', { className: 'alert-words' },
        element('b', { textContent: heading(alert) }), element('small', { textContent: provinceWords(alert.text, alert.place.tile,
          Number(document.querySelector('[data-world-width]')?.dataset.worldWidth)) })),
      element('time'), goButton(alert));
    node.dataset.urgency = alert.urgency;
    node.dataset.alert = String(alert.id);
    return node;
  }

  function paint() {
    const now = performance.now();
    if (!chronicle.hidden) model.seeAll();
    if (pointed) model.hold(now);
    const up = chronicle.hidden ? model.slips(now) : [];
    const listed = chronicle.hidden ? [] : model.all(filter);
    const key = `${up.map(a => a.id)}|${up.length}|${filter}|${listed.map(a => a.id)}|${chronicle.hidden}|${provinceNamesVersion()}`;
    if (key !== shown) {
      shown = key;
      slips.replaceChildren(...up.slice(0, SLIPS).map(alert => card(alert, 'div')),
        ...(up.length > SLIPS ? [element('button', {
          type: 'button', className: 'alert-older', textContent: `+ ${up.length - SLIPS} older · Chronicle`, onclick: () => open(true),
        })] : []));
      rows.replaceChildren(...(listed.length || chronicle.hidden ? listed.map(alert => card(alert, 'li'))
        : [element('li', { className: 'chronicle-empty', textContent: 'Nothing to report.' })]));
    }
    for (const node of [...slips.children, ...rows.children]) {
      const alert = model.all().find(entry => entry.id === Number(node.dataset.alert));
      const time = node.querySelector('time');
      if (alert) node.classList.toggle('alert-leaving', chronicle.hidden && alert.until - now < LEAVE_MS);
      if (alert && time) { const text = age(now - alert.at); if (time.textContent !== text) time.textContent = text; }
    }
    for (const tab of tabs.children) tab.setAttribute('aria-pressed', String(tab.dataset.filter === filter));
    const unseen = model.unseen(), badge = bell.querySelector('b');
    badge.hidden = !unseen;
    badge.textContent = unseen > 99 ? '99+' : String(unseen);
    const live = model.slips(now).length || !chronicle.hidden;
    if (live && !timer) timer = setInterval(paint, 1000);
    else if (!live && timer) { clearInterval(timer); timer = 0; }
  }
  function open(value) {
    chronicle.hidden = !value;
    bell.setAttribute('aria-expanded', String(value));
    shown = '';
    paint();
  }
  bell.addEventListener('click', () => open(chronicle.hidden));
  document.addEventListener('keydown', event => {
    if (event.key !== 'F10' || !playing() || event.repeat || event.shiftKey || event.ctrlKey || event.altKey
      || document.querySelector('dialog[open]')) return;
    event.preventDefault();
    open(chronicle.hidden);
  });
  window.aoeAlertsWorld = id => {
    if (!model.world(id)) return;
    chronicle.hidden = true;
    bell.setAttribute('aria-expanded', 'false');
    shown = '';
    paint();
  };
  window.aoeAlerts = (alert, ageMs) => {
    const entry = model.add(alert, ageMs, performance.now());
    if (!entry) return;
    if (entry.slip && playing()) alertSound(alert);
    shown = '';
    paint();
  };
}
