import { watching } from '/interface/spectate/request.js';
import { cue } from '../sound/mixer.js';
import { actorColour } from '/minimap.js';
import { playerLabel as renderPlayerLabel } from './civilisations.js';

export const stances = ['Enemy', 'Neutral', 'Ally'];

export function playerLabel(tag, name, player, colour) {
  const label = document.createElement(tag);
  renderPlayerLabel(label, name, player);
  label.className = 'diplomacy-name';
  label.style.setProperty('--seat-colour', actorColour(colour));
  return label;
}

/** What the fall of `news` means to the viewer, who wins when nobody else is left. A watcher has none. */
export function tidings(news, lost, realms, viewer) {
  if (!news.length) return;
  if (news.includes(viewer)) return 'defeat';
  const plays = realms.includes(viewer) && !lost.has(viewer);
  return plays && realms.every(id => id === viewer || lost.has(id)) ? 'victory' : 'player-out';
}

export function scoreboard() {
  const panel = document.getElementById('scoreboard');
  const body = document.getElementById('scoreboard-players');
  const grouping = document.getElementById('scoreboard-teams');
  let lost;
  let viewer, players = new Map(), renderedPlayers, points = [], last = '', sort = 0, sign = -1;
  // Which AI plays each realm, asked anew each time the scoreboard opens: another match may have begun.
  let playedBy = new Map(), question = 0;
  const number = new Intl.NumberFormat();

  function row(player, scores, toward, surrendered) {
    const line = document.createElement('tr');
    const name = player.id === viewer ? `${player.realm} (you)` : player.name;
    const heading = document.createElement('th');
    heading.scope = 'row';
    heading.append(playerLabel('span', name, player.id, player.colour));
    const ai = playedBy.get(player.id);
    if (ai) {
      const small = document.createElement('small');
      small.textContent = ai;
      small.title = 'The AI that plays this realm';
      heading.append(small);
    }
    line.append(heading);
    const stance = line.insertCell();
    // A watcher has no stance toward anybody.
    const watched = watching();
    if (!watched) stance.dataset.stance = player.stance;
    stance.textContent = surrendered ? 'Defeated' : watched ? '—' : player.id === viewer ? 'You' : stances[player.stance];
    if (!watched && !surrendered && player.id !== viewer && toward !== player.stance) {
      const incoming = document.createElement('small');
      incoming.textContent = `Toward you: ${stances[toward]}`;
      stance.append(incoming);
    }
    for (const score of scores) line.insertCell().textContent = number.format(score);
    return line;
  }

  async function askPlayers() {
    const mine = ++question;
    try {
      const response = await fetch('/skirmish/players');
      if (!response.ok) throw new Error('The AI players are not known');
      const seats = await response.json();
      if (question !== mine) return;
      playedBy = new Map(seats.map(seat => [seat.player, seat.ai]));
      render();
    } catch {
      // Without the answer the realms stand there without their AIs until the next opening.
    }
  }

  // Each realm falls once; those that had fallen when the board first came are old news.
  function announceLosses() {
    if (!points.length) {
      lost = undefined;
      return;
    }
    const known = lost;
    lost = new Set();
    const realms = [];
    for (let i = 0; i + 7 < points.length; i += 8) {
      realms.push(points[i]);
      if (points[i + 3]) lost.add(points[i]);
    }
    const news = known ? [...lost].filter(id => !known.has(id)) : [];
    const cry = tidings(news, lost, realms, watching() ? undefined : viewer);
    if (cry) cue('Alerts', [cry], 3000);
  }

  function render() {
    if (!panel.open || panel.hidden) return;
    const groups = new Map();
    for (let i = 0; i + 7 < points.length; i += 8) {
      const [id, team, toward, surrendered, ...categories] = points.slice(i, i + 8);
      const player = players.get(id);
      if (!player) continue;
      const group = grouping.checked ? team : id;
      if (!groups.has(group)) groups.set(group, []);
      const sum = categories.reduce((a, b) => a + b, 0);
      groups.get(group).push({ player, scores: [sum, ...categories], toward, surrendered });
    }
    const groupScore = group => group.reduce((sum, entry) => sum + entry.scores[sort], 0);
    const byScore = (a, b) => sign * (a.scores[sort] - b.scores[sort]) || a.player.id - b.player.id;
    const ordered = [...groups].sort(([a, left], [b, right]) =>
      sign * (groupScore(left) - groupScore(right)) || a - b);
    const rows = [];
    for (const [team, group] of ordered) {
      if (group.length > 1) {
        const heading = document.createElement('tr');
        heading.className = 'scoreboard-team';
        const label = heading.insertCell();
        label.colSpan = 2;
        const yours = group.some(entry => entry.player.id === viewer);
        const yourAlliance = yours && group.every(entry => entry.player.stance === 2);
        label.textContent = yourAlliance ? 'Your alliance' : `${players.get(team).realm} alliance network`;
        for (let i = 0; i < 5; i++) {
          const total = group.reduce((sum, entry) => sum + entry.scores[i], 0);
          heading.insertCell().textContent = number.format(total);
        }
        rows.push(heading);
      }
      for (const entry of group.sort(byScore)) {
        rows.push(row(entry.player, entry.scores, entry.toward, entry.surrendered));
      }
    }
    body.replaceChildren(...rows);
  }

  const buttons = [...panel.querySelectorAll('button[data-score]')];
  for (const button of buttons) button.addEventListener('click', () => {
    const column = Number(button.dataset.score);
    sign = column === sort ? -sign : -1;
    sort = column;
    for (const other of buttons) other.parentElement.removeAttribute('aria-sort');
    button.parentElement.setAttribute('aria-sort', sign > 0 ? 'ascending' : 'descending');
    render();
  });
  grouping.addEventListener('change', render);
  panel.addEventListener('toggle', () => {
    if (panel.open) askPlayers();
    render();
  });

  return {
    setPlayers(local, seats) {
      viewer = local;
      players = seats;
      if (players.size) return;
      panel.open = false;
      playedBy = new Map();
      lost = undefined;
      question++;
    },
    update(values) {
      const key = values.join(',');
      const seatsChanged = renderedPlayers !== players;
      renderedPlayers = players;
      panel.hidden = !values.length;
      if (!seatsChanged && key === last) return;
      last = key;
      points = Array.from(values);
      announceLosses();
      render();
    },
  };
}
