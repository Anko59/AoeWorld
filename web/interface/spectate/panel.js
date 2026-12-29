// The spectator's panel (docs/spectator.md): every player's score, stock and
// army, whose view is shown, which army the camera follows, and the clock.
// The page is a spectator when its address has `spectate`; the client joins
// without a seat (crates/client/src/playground_game/everything.rs).
import { set, attribute } from '/interface/dom/update.js';
import { actorColour } from '/minimap.js';
import { access, askAccess, offerPanel } from '/admin/access.js';
import { initCard } from './card.js';
import { openPanel } from './entry.js';

const POLL_MS = 2000;
const SPEEDS = [50, 100, 200, 400, 800, 1600, 3200];
const RESOURCES = ['food', 'wood', 'gold', 'stone'];

export const spectating = () => new URLSearchParams(location.search).has('spectate');

/** Whole game time of a tick, as 1:23:45. */
export function gameTime(tick, hz) {
  const seconds = Math.floor(tick / Math.max(hz, 1));
  const two = value => String(value).padStart(2, '0');
  return `${Math.floor(seconds / 3600)}:${two(Math.floor(seconds / 60) % 60)}:${two(seconds % 60)}`;
}

/** The living first, best score first; a score is [military, economy, technology, society] points. */
export function ranked(players) {
  const total = player => (player.score || []).reduce((sum, part) => sum + part, 0);
  return players.map(player => ({ ...player, total: total(player) }))
    .sort((a, b) => (a.status === 'eliminated') - (b.status === 'eliminated') || b.total - a.total || a.id - b.id);
}

/** The place to look at when following a fight: the largest, but the current one while it is still big. */
export function nextFight(fights, current) {
  const [largest] = fights;
  if (!largest || !current) return largest || null;
  const near = fights.find(fight => Math.hypot(fight.x - current.x, fight.y - current.y) < 60);
  return near && near.fighters * 2 > largest.fighters ? near : largest;
}

/** Whose own view shows this fight: the side already watched, else the one with the most fighters there. */
export function sideOf(fight, watched) {
  const sides = Object.entries(fight.players);
  if (sides.some(([id]) => Number(id) === watched)) return watched;
  return Number(sides.sort((a, b) => b[1] - a[1])[0][0]);
}

/** A camera path `minute,x,y;…` as [{ minute, x, y }], in time order. */
export function cameraPath(text) {
  const points = (text || '').split(';').map(part => part.split(',').map(Number))
    .filter(part => part.length === 3 && part.every(Number.isFinite)).map(([minute, x, y]) => ({ minute, x, y }));
  return points.sort((a, b) => a.minute - b.minute);
}

/** Where the camera is on `path` at `minute`: straight between two points. */
export function pathAt(path, minute) {
  const next = path.findIndex(point => point.minute > minute);
  if (next === 0) return path[0];
  if (next < 0) return path[path.length - 1] ?? null;
  const [a, b] = [path[next - 1], path[next]];
  const part = (minute - a.minute) / (b.minute - a.minute);
  return { x: a.x + (b.x - a.x) * part, y: a.y + (b.y - a.y) * part };
}

// A browser that also holds the person's seat keeps its token; the clock is theirs.
const controller = () => ({ 'X-AoeWorld-Controller-Token': localStorage.getItem('aoeworld.resume-token') || '' });
const post = (path, body) => fetch(path, { method: 'POST', body: JSON.stringify(body),
  headers: { 'Content-Type': 'application/json', ...controller() } });

/** The game menu's way to the admin panel, and a watcher's back to the seat this browser holds. */
function initMenu() {
  const panel = document.getElementById('open-admin'), back = document.getElementById('back-to-game');
  if (!panel || !back) return;
  panel.addEventListener('click', openPanel);
  offerPanel(panel);
  back.addEventListener('click', () => location.assign('/?play=1'));
  back.hidden = !spectating() || !localStorage.getItem('aoeworld.resume-token');
}

/** The admin panel's styles, once. */
export function styles() {
  if (!document.querySelector('link[href="/admin/style.css"]')) document.head.insertAdjacentHTML('beforeend', '<link rel="stylesheet" href="/admin/style.css">');
}

/** The admin panel's displays over the map, loaded when they are first asked for. */
function initStatistics(button, fly) {
  let panel = null, over = null;
  offerPanel(button);
  const show = async shown => {
    if (shown && !panel) {
      styles();
      over = document.createElement('section');
      over.id = 'admin-over-map';
      over.setAttribute('aria-label', 'Statistics');
      over.tabIndex = -1;
      const root = document.createElement('div');
      over.append(root);
      // The keys belong to the panel while it covers the map.
      over.addEventListener('keydown', event => {
        event.stopPropagation();
        if (event.key === 'Escape') show(false);
      });
      root.addEventListener('admin-back', () => location.assign('/?play=1'));
      root.addEventListener('admin-map', ({ detail: { x, y, chosen } }) => { show(false); if (chosen) fly(x, y); });
      root.addEventListener('admin-fly', event => { show(false); fly(event.detail.x, event.detail.y); });
      document.getElementById('playground').append(over);
      const { mount } = await import('/admin/panel.js');
      panel = mount(root);
    }
    over.hidden = !shown;
    attribute(button, 'aria-pressed', String(shown));
    if (shown) { panel.show(); over.focus(); } else { panel?.hide(); button.focus(); }
  };
  button.addEventListener('click', () => show(true));
}

export function initSpectator() {
  initMenu();
  const root = document.getElementById('spectator');
  if (!root || !spectating()) return;
  root.hidden = false;
  document.body.dataset.spectating = 'true';
  const part = name => root.querySelector(`[data-part="${name}"]`);
  const rows = new Map();
  // A film (docs/spectator.md) names its speed and camera in the address.
  const query = new URLSearchParams(location.search);
  const film = Number(query.get('film'));
  let state = null, seats = new Map(), following = null, fight = null;

  const tell = () => root.dispatchEvent(new Event('watch'));
  /** In one player's view the camera goes nowhere that player cannot see: the view changes with it. */
  const show = id => {
    if (document.getElementById('see-everything')?.getAttribute('aria-pressed') === 'false') attribute(root, 'data-player', id);
  };
  const look = (x, y, unit) => {
    attribute(root, 'data-x', x); attribute(root, 'data-y', y);
    if (unit == null) root.removeAttribute('data-unit'); else attribute(root, 'data-unit', unit);
    attribute(root, 'data-following', 'true');
    tell();
  };
  const stopFollowing = () => {
    following = fight = null;
    for (const name of ['data-x', 'data-y', 'data-unit']) root.removeAttribute(name);
    tell();
  };
  /** Leaves the whole map for this player's own view. */
  const watch = id => { stopFollowing(); attribute(root, 'data-player', id); root.dispatchEvent(new Event('choose')); };
  const nameOf = id => state.players.find(player => player.id === id)?.name || seats.get(id)?.realm || `Player ${id}`;
  const largestArmy = player => state.armies.find(army => army.player === player);

  function follow(target) {
    following = target;
    fight = null;
    attribute(root, 'data-following', 'true');
    moveCamera();
    draw();
  }
  function moveCamera() {
    if (!following || !state) return;
    if (following.kind === 'path') {
      const at = pathAt(following.path, state.tick / state.tick_hz / 60);
      if (at) look(at.x, at.y);
      return;
    }
    if (following.kind === 'fights') {
      fight = nextFight(state.fights, fight);
      if (fight) {
        show(sideOf(fight, Number(root.dataset.player)));
        look(fight.x, fight.y);
      }
      return;
    }
    if (following.kind === 'army') {
      const army = state.armies.find(value => value.captain === following.id);
      if (army) {
        show(army.player);
        look(army.x, army.y, army.captain);
      } else stopFollowing();
      return;
    }
    const army = largestArmy(following.id);
    const place = army || state.players.find(player => player.id === following.id)?.army?.centroid;
    if (place) look(place.x, place.y, army?.captain);
  }

  function row(player) {
    let node = rows.get(player.id);
    if (!node) {
      node = document.createElement('tr');
      node.innerHTML = '<th scope="row"><button type="button" class="spectator-name"></button></th><td></td><td></td><td></td><td></td><td></td><td></td><td></td><td></td><td><button type="button" class="spectator-follow">Follow</button></td>';
      node.querySelector('.spectator-name').addEventListener('click', () => watch(player.id));
      node.querySelector('.spectator-follow').addEventListener('click', () => { attribute(root, 'data-player', player.id); tell(); follow({ kind: 'player', id: player.id }); });
      rows.set(player.id, node);
    }
    return node;
  }

  function drawArmies() {
    const list = part('army');
    if (document.activeElement === list) return; // open: it must not change under the pointer
    const chosen = following?.kind === 'army' ? String(following.id) : '';
    const options = state.armies.map(army => new Option(`${nameOf(army.player)}: ${army.size.toLocaleString('en-US')}`, army.captain));
    list.replaceChildren(new Option('Follow an army', ''), ...options);
    list.value = chosen;
  }

  function draw() {
    if (!state) return;
    if (root.dataset.following === 'false' && !film) following = fight = null;
    const shown = Number(root.dataset.player ?? state.players[0]?.id);
    const body = part('players');
    ranked(state.players).forEach((player, index) => {
      const node = row(player);
      if (body.children[index] !== node) body.insertBefore(node, body.children[index] || null);
      set(node.querySelector('button'), 'textContent', nameOf(player.id));
      node.style.setProperty('--seat', actorColour(seats.get(player.id)?.colour));
      attribute(node, 'data-shown', String(player.id === shown));
      attribute(node, 'data-status', player.status);
      const values = [player.total, player.age, player.population, player.army.size, ...RESOURCES.map(kind => Math.floor(player.resources[kind]))];
      values.forEach((value, column) => set(node.children[column + 1], 'textContent', typeof value === 'number' ? value.toLocaleString('en-US') : value));
      attribute(node.querySelector('.spectator-follow'), 'aria-pressed', String(following?.kind === 'player' && following.id === player.id));
    });
    drawArmies();
    attribute(part('fights'), 'aria-pressed', String(following?.kind === 'fights'));
    set(part('time'), 'textContent', gameTime(state.tick, state.tick_hz));
    set(part('speed'), 'textContent', `${state.speed_percent / 100}×`);
    set(part('pause'), 'textContent', state.paused ? 'Resume' : 'Pause');
    const recorded = state.recorded;
    part('seek').hidden = !recorded;
    part('clock').hidden = !state.clock;
    const notes = !recorded ? '' : recorded.differs_at != null ? `This server plays another game than the recorded one since ${gameTime(recorded.differs_at, state.tick_hz)}.`
      : recorded.seeking ? 'Running there…' : recorded.ended ? 'The recording ends here.' : '';
    set(part('note'), 'textContent', notes);
  }

  /** An address without a place begins at the person's capital, or the leader's: the world's middle may be open sea. */
  let placed = film || query.has('camera') || /[#&]x=/.test(location.hash);
  function begin() {
    placed = true;
    const players = ranked(state.players), realm = players.find(({ kind }) => kind === 'human') ?? players[0];
    const [town] = realm?.town_centers ?? [];
    if (town && !following) look(town.x, town.y);
  }

  let polling;
  async function refresh() {
    try {
      const response = await fetch('/spectate', { headers: controller() });
      // Where a person plays, only the admin panel shows the match: ask, then join again.
      if (response.status === 403) {
        if (await askAccess()) { location.reload(); return; }
        // Who gave up is not asked again: a reload asks anew.
        clearInterval(polling);
      }
      if (!response.ok) { set(part('note'), 'textContent', await response.text()); return; }
      state = await response.json();
      // The server ends the connection to show a recorded game at an earlier moment: a watcher has no
      // place to lose, so the page connects again by itself (`connection_label` in the client).
      if (document.getElementById('connection')?.textContent.endsWith('reconnecting')) document.getElementById('reconnect')?.click();
      if (root.dataset.following === 'false' && !film) following = fight = null;
      if (!placed) begin();
      moveCamera();
      draw();
    } catch (error) { /* the next poll tries again */ }
  }
  // The card draws from the administration's record: without access a click opens none.
  access().then(({ access }) => { if (access) initCard(() => state); });
  if (part('statistics')) initStatistics(part('statistics'), (x, y) => { stopFollowing(); look(x, y); });
  const change = async (path, body) => { await post(path, body); await refresh(); };
  const speed = step => {
    const index = SPEEDS.findIndex(value => value >= state.speed_percent);
    const next = SPEEDS[Math.min(SPEEDS.length - 1, Math.max(0, index + step))];
    change('/match/speed', { percent: next });
  };
  // Realm names and colours come with the client's own view of the match.
  window.addEventListener('aoe-seats', event => { seats = event.detail.seats; draw(); });
  part('fights').addEventListener('click', () => (following?.kind === 'fights' ? (stopFollowing(), draw()) : follow({ kind: 'fights' })));
  part('army').addEventListener('change', event => {
    const { value } = event.target;
    event.target.blur();
    if (value) follow({ kind: 'army', id: Number(value) }); else { stopFollowing(); draw(); }
  });
  part('slower').addEventListener('click', () => speed(-1));
  part('faster').addEventListener('click', () => speed(1));
  part('pause').addEventListener('click', () => change('/match/pause', { paused: !state.paused }));
  part('seek').addEventListener('submit', event => {
    event.preventDefault();
    const minutes = Number(part('minutes').value);
    if (Number.isFinite(minutes) && minutes >= 0) change('/spectate/seek', { tick: Math.round(minutes * 60 * state.tick_hz) });
  });
  if (film) {
    document.body.dataset.filming = 'true';
    // The clock stands until the page shows the match, then runs at the film's speed.
    const wait = setInterval(async () => {
      const scene = document.getElementById('scene').dataset;
      if (scene.connected !== 'true' || scene.viewPainted !== 'true' || Number(scene.chunksPending)) return;
      clearInterval(wait);
      const answers = [await post('/match/speed', { percent: film }), await post('/match/pause', { paused: false })];
      document.body.dataset.film = answers.every(answer => answer.ok) ? 'running' : 'refused';
    }, 250);
  }
  const path = cameraPath(query.get('camera'));
  if (path.length) following = { kind: 'path', path };
  else if (query.get('camera') === 'fights') following = { kind: 'fights' };
  polling = setInterval(refresh, POLL_MS);
  refresh();
}
