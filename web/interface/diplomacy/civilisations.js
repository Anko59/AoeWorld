import { announceCivilisation } from '/interface/theme/art.js';
import { civilisationEmblem } from './emblems.js';

const labels = new WeakMap();
let world, seats = new Map(), request;

export function playerCivilisation(player) {
  return seats.get(player);
}

function draw(label) {
  const entry = labels.get(label);
  const civilisation = playerCivilisation(entry.player);
  announceViewer();
  if (entry.renderedName === entry.name && entry.renderedCivilisation === civilisation) return;
  entry.renderedName = entry.name;
  entry.renderedCivilisation = civilisation;
  label.textContent = entry.name;
  if (!civilisation) return;
  const badge = document.createElement('span');
  badge.className = 'civilisation-identity';
  badge.append(civilisationEmblem(civilisation), civilisation.name);
  label.append(' ', badge);
}

export function playerLabel(label, name, player) {
  let entry = labels.get(label);
  if (!entry) {
    entry = {};
    labels.set(label, entry);
    label.setAttribute('data-player-label', '');
  }
  entry.name = name;
  entry.player = player;
  draw(label);
}

function refresh() {
  for (const label of document.querySelectorAll('[data-player-label]')) draw(label);
}

function announceViewer() {
  const name = playerCivilisation(window.aoeDiplomacy?.viewer)?.name;
  if (name) announceCivilisation(name);
}

export function initPlayerCivilisations() {
  window.aoeCivilisations = {
    nameOf: player => playerCivilisation(player)?.name,
    viewerName: () => playerCivilisation(window.aoeDiplomacy?.viewer)?.name,
    async world(next) {
      if (next === world) return;
      request?.abort();
      world = next;
      seats.clear();
      refresh();
      if (next == null) return;
      request = new AbortController();
      const { signal } = request;
      try {
        const response = await fetch(`/civilisations/match/${next}`, { signal });
        if (!response.ok) throw new Error('Civilisation roster unavailable');
        const roster = await response.json();
        if (signal.aborted) return;
        seats = new Map(roster.map(seat => [seat.player, seat]));
        refresh();
        announceViewer();
      } catch {
        if (!signal.aborted) world = undefined;
      }
    },
  };
}
