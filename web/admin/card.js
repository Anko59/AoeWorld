// The realm card for the live map without fog: click a unit, an army or a town
// there and its realm's card stands beside the picture.
import { ask, realmsNow } from './data.js';
import { arrange, askCivilisations, askHistory, askNow } from './load.js';
import { readMatch } from './match.js';
import { pickedCard } from './views/card.js';

const OLD_MS = 30_000;

/** `show({ player, kind, x, y, size, name })`: kind is army, town, unit, land or fight; `hide()` forgets everything. */
export function mountCard(root) {
  let match = null, read = 0, wanted = null;

  function hide() {
    wanted = match = null;
    root.classList.remove('overseer', 'beside');
    root.replaceChildren();
  }
  async function show(thing) {
    const mine = wanted = thing;
    if (!match || Date.now() - read > OLD_MS) {
      const [now, history] = await Promise.all([askNow(realmsNow), askHistory(ask)]);
      if (wanted !== mine) return;
      const civilisations = await askCivilisations(ask, now.now.world);
      if (wanted !== mine) return;
      match = readMatch(arrange({ ...now, ...history, ...civilisations }));
      read = Date.now();
    }
    const realm = match.realms.find(({ number }) => number === thing.player);
    if (!realm) { hide(); return; }
    root.classList.add('overseer', 'beside');
    root.replaceChildren(pickedCard(match, { ...thing, id: realm.id }, match.last, { close: hide }));
  }
  return { show, hide };
}
