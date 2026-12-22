// The spectator's panel (docs/spectator.md): every player's score, stock and
// army, whose view is shown, which army the camera follows, and the clock.
// The page is a spectator when its address has `spectate`; the client joins
// without a seat (crates/client/src/playground_game/everything.rs).
import { set, attribute } from '/interface/dom/update.js';
import { actorColour } from '/minimap.js';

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

const post = (path, body) => fetch(path, { method: 'POST', body: JSON.stringify(body),
  headers: { 'Content-Type': 'application/json', 'X-AoeWorld-Controller-Token': localStorage.getItem('aoeworld.resume-token') || '' } });

export function initSpectator() {
  const root = document.getElementById('spectator');
  if (!root || !spectating()) return;
  root.hidden = false;
  document.body.dataset.spectating = 'true';
  const part = name => root.querySelector(`[data-part="${name}"]`);
  const rows = new Map();
  let state = null, seats = new Map(), following = null, fight = null;

  const tell = () => root.dispatchEvent(new Event('watch'));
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
  const watch = id => { attribute(root, 'data-player', id); stopFollowing(); };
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
    if (following.kind === 'fights') {
      fight = nextFight(state.fights, fight);
      if (fight) look(fight.x, fight.y);
      return;
    }
    const army = following.kind === 'army' ? state.armies.find(value => value.general === following.id) : largestArmy(following.id);
    const place = army || state.players.find(player => player.id === following.id)?.army?.centroid;
    if (place) look(place.x, place.y, army?.general);
  }

  function row(player) {
    let node = rows.get(player.id);
    if (!node) {
      node = document.createElement('tr');
      node.innerHTML = '<th scope="row"><button type="button" class="spectator-name"></button></th><td></td><td></td><td></td><td></td><td></td><td></td><td></td><td><button type="button" class="spectator-follow">Follow</button></td>';
      node.querySelector('.spectator-name').addEventListener('click', () => watch(player.id));
      node.querySelector('.spectator-follow').addEventListener('click', () => { watch(player.id); follow({ kind: 'player', id: player.id }); });
      rows.set(player.id, node);
    }
    return node;
  }

  function draw() {
    if (!state) return;
    if (root.dataset.following === 'false') following = fight = null;
    const shown = Number(root.dataset.player ?? state.players[0]?.id);
    const body = part('players');
    ranked(state.players).forEach((player, index) => {
      const node = row(player);
      if (body.children[index] !== node) body.insertBefore(node, body.children[index] || null);
      set(node.querySelector('button'), 'textContent', player.name || seats.get(player.id)?.realm || `Player ${player.id}`);
      node.style.setProperty('--seat', actorColour(seats.get(player.id)?.colour));
      attribute(node, 'data-shown', String(player.id === shown));
      attribute(node, 'data-status', player.status);
      const values = [player.total, player.age, player.population, player.army.size, ...RESOURCES.slice(0, 3).map(kind => Math.floor(player.resources[kind]))];
      values.forEach((value, column) => set(node.children[column + 1], 'textContent', typeof value === 'number' ? value.toLocaleString('en-US') : value));
      attribute(node.querySelector('.spectator-follow'), 'aria-pressed', String(following?.kind === 'player' && following.id === player.id));
    });
    attribute(part('fights'), 'aria-pressed', String(following?.kind === 'fights'));
    set(part('time'), 'textContent', gameTime(state.tick, state.tick_hz));
    set(part('speed'), 'textContent', `${state.speed_percent / 100}×`);
    set(part('pause'), 'textContent', state.paused ? 'Resume' : 'Pause');
    const recorded = state.recorded;
    part('seek').hidden = !recorded;
    part('clock').hidden = state.human;
    const notes = !recorded ? '' : recorded.differs_at != null ? `This server plays another game than the recorded one since ${gameTime(recorded.differs_at, state.tick_hz)}.`
      : recorded.seeking ? 'Running there…' : recorded.ended ? 'The recording ends here.' : '';
    set(part('note'), 'textContent', notes);
  }

  async function refresh() {
    try {
      const response = await fetch('/spectate');
      if (!response.ok) { set(part('note'), 'textContent', await response.text()); return; }
      state = await response.json();
      if (root.dataset.following === 'false') following = fight = null;
      moveCamera();
      draw();
    } catch (error) { /* the next poll tries again */ }
  }
  const change = async (path, body) => { await post(path, body); await refresh(); };
  const speed = step => {
    const index = SPEEDS.findIndex(value => value >= state.speed_percent);
    const next = SPEEDS[Math.min(SPEEDS.length - 1, Math.max(0, index + step))];
    change('/match/speed', { percent: next });
  };
  // Realm names and colours come with the client's own view of the match.
  window.addEventListener('aoe-seats', event => { seats = event.detail.seats; draw(); });
  part('fights').addEventListener('click', () => (following?.kind === 'fights' ? (stopFollowing(), draw()) : follow({ kind: 'fights' })));
  part('slower').addEventListener('click', () => speed(-1));
  part('faster').addEventListener('click', () => speed(1));
  part('pause').addEventListener('click', () => change('/match/pause', { paused: !state.paused }));
  part('seek').addEventListener('submit', event => {
    event.preventDefault();
    const minutes = Number(part('minutes').value);
    if (Number.isFinite(minutes) && minutes >= 0) change('/spectate/seek', { tick: Math.round(minutes * 60 * state.tick_hz) });
  });
  refresh();
  setInterval(refresh, POLL_MS);
}
