// The first page's game: the newest film of the tournament and its strongest AI,
// from the same results as the tournament's page. Without them nothing shows.
import { h, SOURCE } from './ai/dom.js';
import { credit, player } from './ai/games.js';
import { ranked } from './ai/ranking.js';
import { setFamilies, shield } from './ai/shields.js';

const film = document.getElementById('newest');
const best = document.getElementById('champion');

try {
  const answer = await fetch(SOURCE);
  if (!answer.ok) throw new Error(`${answer.status}`);
  const data = await answer.json();
  const { families, videos } = data;
  setFamilies(families);
  const newest = videos.find((video) => video.picture);
  if (newest) film.replaceChildren(player(newest), h('figcaption', {}, `${newest === videos[0] ? 'Newest film. ' : ''}${newest.title}`, credit()));
  else film.remove();
  // The AI at the top of the tournament page, by its rule: the surest rating, not the highest.
  const [first] = ranked(data);
  if (first)
    best.replaceChildren(
      shield(first.family, 44),
      h('span', {}, h('small', {}, 'Strongest in the AI tournament now'), h('b', {}, first.name), h('small', {}, `by the live rating, after ${first.games} games`)),
    );
  else best.remove();
} catch {
  film.remove();
  best.remove();
}
