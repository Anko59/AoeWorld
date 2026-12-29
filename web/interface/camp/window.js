import { entityIcon, icon } from '/interface/ui-art.js';
import { buildingCodes, buildingKind, names, price } from '/interface/menu/catalog.js';
import { camp, campsChanged, kindsCost, siteKinds } from '/interface/menu/camp.js';
import { campPlan } from '/interface/camp/plan.js';

// The window in which a player lays out war camps. A camp is a list of kind,
// x, y and turned; Rust checks each step on it and the server keeps it.
const REFUSED = ['', 'This building has no place in a camp', 'Something stands there already', 'Too far from the middle of the camp',
  'The camp cannot hold more buildings', 'Nothing stands there'];
// What a name may take in the save, where an accented letter counts twice.
const NAME_BYTES = 48;
const ages = ['Dark Age', 'Feudal Age', 'Castle Age', 'Imperial Age'];
const resources = ['food', 'wood', 'gold', 'stone'];
// The buildings an army needs come first.
const first = ['Barracks', 'ArcheryRange', 'Stable', 'SiegeWorkshop', 'House', 'Blacksmith', 'Monastery', 'Castle', 'WatchTower',
  'StoneWall', 'StoneGate', 'PalisadeWall', 'PalisadeGate', 'University', 'Market'];
const rank = code => {
  const pos = first.indexOf(buildingKind(code));
  return pos < 0 ? first.length : pos;
};

const arrows = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };

const markup = `
  <header><h2 id="camp-title">Edit war camp</h2><button class="button-icon" type="button" data-do="close" aria-label="Close war camp" title="Close"><span aria-hidden="true">×</span></button></header>
  <div class="camp-tabs"><div role="group" aria-label="Your war camps"></div>
    <label>Name <input maxlength="40" autocomplete="off" spellcheck="false"></label></div>
  <div class="camp-body">
    <div class="camp-list"><section class="camp-palette" role="group" aria-label="Buildings"></section>
      <button type="button" class="camp-more" data-do="more" tabindex="-1">▾ More buildings</button></div>
    <section class="camp-ground"><canvas aria-label="Ground plan of the camp" tabindex="0"></canvas>
      <div class="camp-tools"><button type="button" data-do="undo">Undo</button><button type="button" data-do="take">Take away</button>
        <button type="button" data-do="gate">Turn gate</button><button type="button" data-do="turn">Turn camp</button>
        <span>Drag moves a building or the ground, also with the arrow keys or the right button · right-click takes away · wheel zooms<br>
          Numbers are the free tiles between buildings: <b>red</b> where units cannot pass, one tile is enough</span></div></section>
    <aside><h3>Price now</h3><dl></dl><h3>In this camp</h3><ul></ul><p class="camp-later"></p></aside>
  </div>
  <p class="camp-status" role="status"></p>
  <footer><span><button type="button" data-do="default">Back to default</button> <button type="button" data-do="remove">Remove this camp</button></span>
    <span><button type="button" data-do="save">Save</button> <button type="button" class="button-primary" data-do="place">Save and place</button></span></footer>`;

export function initCamps() {
  let save, known, wasm, dialog, plan, kinds = [], index = 0, sites = [], past = [], tool = null, waiting = null;
  const find = selector => dialog.querySelector(selector);
  const say = (text, bad = false) => { const status = find('.camp-status'); status.textContent = text; status.dataset.bad = String(bad); };
  const button = name => find(`[data-do=${name}]`);

  function step(kind, values) {
    const [refusal, ...next] = wasm.camp_edit(Int32Array.from(sites), kind, Int32Array.from(values));
    if (refusal) { say(REFUSED[refusal], true); return false; }
    change(next);
    return true;
  }
  function change(next, whole = false) {
    past.push(sites); sites = next;
    say(''); plan.show(sites, whole); describe();
  }
  function describe() {
    const rules = window.aoeBuildings?.buildings, codes = siteKinds(sites), counts = new Map();
    for (const code of codes) counts.set(code, (counts.get(code) ?? 0) + 1);
    // As the button that places the camp: what is left out now is not in the price.
    const costs = open => rules ? kindsCost(rules, codes.filter(code => kinds[code].open === open)) : [0, 0, 0, 0];
    const cost = costs(true), rest = price(costs(false));
    find('dl').innerHTML = cost.map((amount, at) => amount
      ? `<dt>${icon('resources', resources[at], resources[at])}</dt><dd>${amount.toLocaleString('en')} ${resources[at]}</dd>` : '').join('') || '<dd>Nothing yet</dd>';
    find('ul').replaceChildren(...[...counts].map(([code, count]) => {
      const row = document.createElement('li');
      row.textContent = `${count} × ${names[buildingKind(code)]}`;
      return row;
    }));
    const later = [...counts.keys()].filter(code => !kinds[code].open).map(code => `${names[buildingKind(code)]} (${needs(code)})`);
    find('.camp-later').textContent = later.length ? `Left out until you can build them: ${later.join(', ')}.${
      rest ? ` Not in the price: ${rest} more.` : ''}` : '';
    button('undo').disabled = !past.length;
    button('remove').hidden = index >= camp.own.length;
    button('save').disabled = button('place').disabled = !sites.length || waiting !== null;
    chosen();
  }
  function needs(code) {
    const rule = window.aoeBuildings?.buildings?.[code];
    if (!rule) return '';
    return rule.requires === undefined ? ages[rule.age] : `${ages[rule.age]}, ${names[buildingKind(rule.requires)]}`;
  }
  function chosen() {
    const site = plan.chosen();
    button('take').disabled = !site;
    button('gate').disabled = !site || !buildingKind(site[0]).endsWith('Gate');
  }
  function pick(code) {
    tool = tool === code ? null : code;
    find('.camp-palette').querySelectorAll('button').forEach(cell => cell.setAttribute('aria-pressed', String(Number(cell.dataset.kind) === tool)));
    plan.tool(tool); chosen();
  }
  function tabs() {
    const group = find('.camp-tabs div');
    const tab = (label, at) => {
      const node = document.createElement('button');
      node.type = 'button'; node.textContent = label; node.setAttribute('aria-pressed', String(at === index));
      node.addEventListener('click', () => show(at));
      return node;
    };
    group.replaceChildren(...camp.own.map(({ name }, at) => tab(name, at)), tab('+ New camp', camp.own.length));
  }
  function free() {
    const taken = new Set(camp.own.map(({ name }) => name));
    for (let at = 1; ; at++) { const name = at === 1 ? 'My war camp' : `My war camp ${at}`; if (!taken.has(name)) return name; }
  }
  // A new camp starts as the default one: changing it is quicker than starting from bare ground.
  function show(at) {
    index = Math.min(at, camp.own.length);
    const kept = camp.own[index];
    past = []; waiting = null;
    sites = kept ? kept.sites : Array.from(wasm.camp_default(camp.size));
    find('input').value = kept ? kept.name : free();
    say(''); tabs(); plan.show(sites, true); describe();
  }
  function keep(then) {
    const name = find('input').value.trim();
    if (!name) { say('Give the camp a name first', true); find('input').focus(); return; }
    if (new TextEncoder().encode(name).length > NAME_BYTES) { say('This name is too long. Try a shorter one.', true); find('input').focus(); return; }
    if (!save(index, name, Int32Array.from(sites))) { say('This camp could not be sent', true); return; }
    waiting = { index, then, late: setTimeout(() => { waiting = null; say('The game did not confirm the camp. Try again.', true); describe(); }, 5000) };
    say('Saving…'); describe();
  }
  function place() {
    camp.chosen = index; campsChanged();
    window.aoeBuildings?.command(33, index);
    if (document.getElementById('scene')?.dataset.camp !== 'armed') { say('Saved. Select villagers first, or place it from the far view.', true); return; }
    dialog.close();
    document.getElementById('scene')?.focus();
  }
  const actions = {
    close: () => dialog.close(),
    more() { const list = find('.camp-palette'); list.scrollBy({ top: list.clientHeight - 40, behavior: 'smooth' }); },
    undo() { sites = past.pop() ?? sites; say(''); plan.show(sites); describe(); },
    take() { const site = plan.chosen(); if (site) step(2, site.slice(1, 3)); },
    gate() { const site = plan.chosen(); if (site) step(4, site.slice(1, 3)); },
    turn() { if (step(5, [])) plan.show(sites, true); },
    default: () => change(Array.from(wasm.camp_default(camp.size)), true),
    // What was on the plan stays there as a new camp until the window closes.
    remove() {
      if (!save(index, '', new Int32Array())) return;
      if (camp.chosen >= index) camp.chosen = -1;
      waiting = { index: -1 }; say('Removed. Save keeps the plan as a new camp.');
    },
    save: () => keep(null),
    place: () => keep(place),
  };
  function build() {
    dialog = document.createElement('dialog');
    dialog.id = 'camp-editor'; dialog.setAttribute('aria-labelledby', 'camp-title'); dialog.innerHTML = markup;
    document.body.append(dialog);
    plan = campPlan(find('canvas'), { step, choose: () => queueMicrotask(chosen),
      gaps: (others, site) => wasm.camp_gaps(Int32Array.from(others), Int32Array.from(site)) });
    for (const node of dialog.querySelectorAll('[data-do]')) node.addEventListener('click', () => actions[node.dataset.do]());
    const list = find('.camp-palette'), more = () => { button('more').hidden = list.scrollTop + list.clientHeight >= list.scrollHeight - 4; };
    list.addEventListener('scroll', more); new ResizeObserver(more).observe(list);
    // Keys of the plan never reach the match behind the window.
    dialog.addEventListener('keydown', event => {
      event.stopPropagation();
      if (event.target.matches('input')) return;
      if (event.key === 'Escape' && tool !== null) { event.preventDefault(); pick(tool); }
      else if (arrows[event.key]) { event.preventDefault(); plan.pan(...arrows[event.key]); }
      else if (event.key === 'Delete' || event.key === 'Backspace') actions.take();
      else if (event.key.toLowerCase() === 'r') actions[button('gate').disabled ? 'turn' : 'gate']();
      else if (event.key.toLowerCase() === 'z' && (event.ctrlKey || event.metaKey) && past.length) actions.undo();
    });
  }
  function drawPalette() {
    const palette = kinds.flatMap(({ allowed }, code) => allowed ? [code] : [])
      .sort((a, b) => rank(a) - rank(b));
    find('.camp-palette').replaceChildren(...palette.map(code => {
      const kind = buildingKind(code), cell = document.createElement('button');
      cell.type = 'button'; cell.dataset.kind = String(code); cell.setAttribute('aria-pressed', String(code === tool));
      cell.innerHTML = entityIcon(kind);
      const label = document.createElement('span');
      label.textContent = names[kind];
      cell.append(label);
      if (!kinds[code].open) {
        const note = document.createElement('small');
        note.textContent = needs(code);
        cell.append(note);
      }
      cell.title = kinds[code].open ? names[kind] : `${names[kind]} · needs ${needs(code)}`;
      cell.toggleAttribute('data-later', !kinds[code].open);
      cell.addEventListener('click', () => pick(code));
      return cell;
    }));
  }
  // R turns the armed camp on the map, before any command key sees it.
  addEventListener('keydown', event => {
    const scene = document.getElementById('scene');
    if (event.key.toLowerCase() !== 'r' || event.ctrlKey || event.metaKey || event.altKey || document.querySelector('dialog[open]')
      || event.target.matches?.('input, textarea, select') || scene?.dataset.orderMode !== 'build' || scene.dataset.camp !== 'armed') return;
    event.preventDefault(); event.stopImmediatePropagation();
    window.aoeBuildings?.command(34, 0);
  }, true);

  window.aoeCamps = {
    bind(keepCamp, readKinds) { save = keepCamp; known = readKinds; },
    // The camps as the server keeps them: after joining, loading and every change.
    update(list, rows) {
      camp.own = Array.from(list, (name, at) => ({ name, sites: Array.from(rows[at]) }));
      if (camp.chosen >= camp.own.length) camp.chosen = -1;
      campsChanged();
      if (!dialog?.open) return;
      const { index: saved, then, late } = waiting ?? {};
      clearTimeout(late); waiting = null;
      if (saved === -1 || index > camp.own.length) index = camp.own.length;
      tabs(); describe();
      if (saved === undefined || saved < 0) return;
      if (!camp.own[saved]) { say(''); return; }
      past = []; say(`Saved as “${camp.own[saved].name}”`);
      // Rust still holds the game while it calls this: whatever asks it for more waits until it is done.
      if (then) queueMicrotask(then);
    },
    async open() {
      if (!save) return;
      wasm ??= await import('/pkg/aoe_client.js');
      if (!dialog) build();
      window.dispatchEvent(new Event('blur'));
      const [colour, ...values] = known();
      kinds = Array.from({ length: buildingCodes }, (_, code) => {
        const kind = buildingKind(code);
        const [side, depth, picture, turned, open] = values.slice(code * 5, code * 5 + 5);
        return { side, depth, picture, turned, allowed: open >= 0, open: open === 1, line: kind.endsWith('Wall') || kind === 'Road' };
      });
      tool = null;
      drawPalette();
      dialog.showModal();
      plan.kinds(kinds, colour); plan.tool(null);
      show(camp.chosen >= 0 ? camp.chosen : camp.own.length ? 0 : camp.own.length);
    },
  };
}
