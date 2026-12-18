import { entityIcon } from '../ui-art.js';
import { reportManager } from '/interface/hierarchy/mount.js';
import { crewManager } from '/interface/hierarchy/sources.js';
import { escapeMarkup, renderFields } from './render.js';

// These are role portraits. The order holder and the crew come from the
// selected hero's status, so a released crew no longer shows the King.
export function chainMarkup(links) {
  return links.filter(Boolean).map(([kind, text]) =>
    `<span>${entityIcon(kind)}${escapeMarkup(text)}</span>`).join(' › ');
}

export function crewStatus(id, kind, crewKind, label, held) {
  const [role, crew, report, order] = label.split(' · ');
  reportManager(kind, label ? crewManager(kind, label, held) : null);
  const links = [held && ['Vassal', 'King'], [kind, role], [crewKind, crew]];
  renderFields({
    [id + '-panel']: { hidden: !label, 'data-held': held },
    // The manager card shows the chain, order and report in Overview; card.css hides these lines
    // there only, so Details (where the card is hidden) still shows them.
    [id + '-chain']: { innerHTML: label ? chainMarkup(links) : '', 'data-carded': !!label },
    [id + '-order']: { textContent: order ? 'Order · ' + order : '', 'data-carded': !!label },
    [id + '-report']: { textContent: report ? 'Report · ' + report : '', 'data-carded': !!label },
    [id + '-status']: { title: label },
  });
}
