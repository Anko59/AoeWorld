// What happened between the realms: conquests and pacts, as words, as marks on
// the timeline and as lines on the map.
import { clock } from './dom.js';

/** Kinds of `/admin/events` by their group; `age` is told by the chart of the ages. */
const GROUPS = { seat: 'conquest', manager: 'conquest', king: 'king', kingdom: 'king', truce: 'pact', alliance: 'pact', land: 'pact', war: 'pact' };
export const COLOURS = { conquest: '#7a3b12', king: '#d9a520', pact: '#3f7a4d', truce: '#8fd39a', alliance: '#86b6ff', land: '#ffe08a' };
export const CROWN = 'M1 11L0 3L4 6.5L7 0L10 6.5L14 3L13 11Z';
export const groupOf = event => GROUPS[event.kind];

export const happened = match => (match.events ?? []).filter(event => groupOf(event));

export function words(match, event) {
  const name = id => match.realms[id]?.name ?? 'nobody', one = name(event.id), by = name(event.by), other = name(event.with);
  switch (event.kind) {
    case 'seat': return `${by} took a town of ${one}`;
    case 'manager': return `${by} killed a manager of ${one}`;
    case 'king': return `${by} killed the king of ${one}`;
    case 'kingdom': return `${by} took the kingdom of ${one}`;
    case 'truce': return `${one} and ${other} made a truce${event.until ? ` until ${clock(event.until * match.minutes)}` : ''}`;
    case 'alliance': return `${one} and ${other} became allies`;
    case 'land': return `${one} gave land to ${by}`;
    default: return `${one} went to war with ${other}`;
  }
}

/** The truces and alliances that hold at a moment: a war or the truce's own time ends them. */
export function pactsAt(match, at) {
  const held = new Map();
  for (const event of happened(match)) {
    if (event.at > at + 0.5) break;
    if (event.with === undefined) continue;
    const key = [event.id, event.with].sort((a, b) => a - b).join('-');
    if (event.kind === 'war') held.delete(key);
    else held.set(key, event);
  }
  return [...held.values()].filter(event => event.until === undefined || event.until > at);
}
