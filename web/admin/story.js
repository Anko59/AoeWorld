// What was agreed between the realms: truces, alliances and wars, as words, as
// marks on the timeline and as lines on the map.
const PLURALS = { truce: 'truces', alliance: 'alliances', war: 'wars that began' };
/** On parchment. */
export const COLOURS = { truce: '#3f7a4d', alliance: '#2f6596', war: '#1f140b' };
const SHADES = { truce: 'Green', alliance: 'Blue', war: 'Black' };

/** The events of `/admin/events` between two realms; ages and falls have displays of their own. */
const between = match => (match.events ?? []).filter(event => event.kind in COLOURS);
/** Those whose moment is known: what already held when the record began is no news of that moment. */
export const happened = match => between(match).filter(event => !event.before);

export function words(match, event) {
  const [one, other] = [event.id, event.with].map(id => match.realms[id]?.name ?? 'nobody');
  switch (event.kind) {
    case 'truce': return `${one} and ${other} made a truce`;
    case 'alliance': return `${one} and ${other} became allies`;
    default: return `${one} went to war with ${other}`;
  }
}

/** What the marks mean, only of the kinds this match has. */
export const legend = match => Object.keys(COLOURS).filter(kind => happened(match).some(event => event.kind === kind)).map(kind => ` ${SHADES[kind]}: ${PLURALS[kind]}.`);

/** The truces and alliances that hold at a moment: a war ends them. */
export function pactsAt(match, at) {
  const held = new Map();
  for (const event of between(match)) {
    if (event.at > at + 0.5) break;
    const key = [event.id, event.with].sort((a, b) => a - b).join('-');
    if (event.kind === 'war') held.delete(key);
    else held.set(key, event);
  }
  return [...held.values()];
}
