// The first page's game: the newest film of the tournament and its strongest AI,
// from the same results as the tournament's page. Without them nothing shows.
import { h, SOURCE } from './ai/dom.js';
import { player } from './ai/games.js';
import { setFamilies, shield } from './ai/shields.js';

const film = document.getElementById('newest');
const best = document.getElementById('champion');

try {
  const answer = await fetch(SOURCE);
  if (!answer.ok) throw new Error(`${answer.status}`);
  const { ais, families, videos } = await answer.json();
  setFamilies(families);
  const newest = videos.find((video) => video.picture);
  if (newest) film.replaceChildren(player(newest), h('figcaption', {}, `Newest film. ${newest.title}`));
  else film.remove();
  const champion = ais.find((ai) => ai.state === 'champion');
  if (champion)
    best.replaceChildren(
      shield(champion.family, 44),
      h('span', {}, h('small', {}, 'Strongest in the AI tournament now'), h('b', {}, champion.name), h('small', {}, `by the live rating, after ${champion.games} games`)),
    );
  else best.remove();
} catch {
  film.remove();
  best.remove();
}
