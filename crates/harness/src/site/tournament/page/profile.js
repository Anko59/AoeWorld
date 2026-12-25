// One AI: its idea, where it comes from, how it does and whom it beats.
import { timeChart } from './charts.js';
import { anyone, compact, dollars, empty, h, isGameAi, known, load, margin, micros, number, plural, seconds, section, share, signed, table, times, when } from './dom.js';
import { filmOf, gameTable, newestFilms, videoCards } from './games.js';
import { ranked, stateName } from './ranking.js';
import { aiLink, colour, shield } from './shields.js';

const KINDS = {
  scratch: 'written from nothing',
  rewrite: 'rewritten from its parent',
  improve: 'made from its parent',
  combine: 'made from two parents',
  numbers: 'its parent with other numbers',
  reference: 'built in',
};

/** Under this many starts the luck of single games outweighs the AI. */
const FEW = 30;

const kin = (title, ids, data) =>
  ids.length > 0 &&
  h('p', { class: 'cast' }, h('span', { class: 'quiet' }, title), ids.map((id) => aiLink(data.byId.get(id), id)));

function facts(ai, place, data) {
  const rows = [
    ['Rating', known(ai.rating) ? `${number(ai.rating)} ± ${number(margin(ai))}` : 'none yet'],
    ['Place', place ? `${place}` : '–'],
    ['Games', number(ai.games)],
    data.ais.some((one) => one.wins > 0) && ['Won', share(ai.wins, ai.games)],
    anyone(data.ais, 'cost_us') && ['Per decision', micros(ai.cost_us)],
    anyone(data.ais, 'server_load') && ['Server load', load(ai)],
    anyone(data.ais, 'originality') && ['Originality', known(ai.originality) ? `${number(100 * ai.originality)}%` : '–'],
    known(ai.tokens) && ['Tokens to write', compact(ai.tokens)],
    ai.usd > 0 && ['Cost to write', dollars(ai.usd)],
  ].filter(Boolean);
  return h('dl', { class: 'tiles' }, rows.map(([label, value]) => h('div', {}, h('dt', {}, label), h('dd', {}, value))));
}

/** Good and bad starting places, next to the AIs that had the very same ones. */
function places({ starts }) {
  if (!starts?.starts) return null;
  const outlasted = (score) => share(score, 1);
  const rows = [
    ['Best start', outlasted(starts.best.score), starts.best.map],
    ['Typical start', outlasted(starts.typical)],
    ['Worst start', outlasted(starts.worst.score), starts.worst.map],
    ['Against others there', `${signed(100 * starts.lead)} points`],
  ];
  return section(
    'From good and bad starts',
    `Its fitness, the root of its share of all realms’ strength at the end, over ${plural(starts.starts, 'starting place')}. The last figure compares it with the other AIs that had the same places.`,
    h('dl', { class: 'tiles' }, rows.map(([label, value, map]) => h('div', {}, h('dt', {}, label), h('dd', {}, value), map && h('small', {}, map)))),
  );
}

/** `land-20` in words; a kind this page does not know keeps its own name. */
function kindName(kind) {
  const [, ground, size] = /^(land|water)-(\d+|save)$/.exec(kind) ?? [];
  if (!ground) return kind;
  return `${ground === 'land' ? 'On land' : 'Across water'}, ${size === 'save' ? 'from a save' : `${size} realms`}`;
}

/** How it does in each kind of game, next to the average realm there. */
function grounds({ kinds = [] }) {
  if (!kinds.length) return null;
  const few = kinds.some((one) => one.starts < FEW);
  return section(
    'On land and across water',
    `Its fitness, the root of its share of all realms’ strength at the end, next to the average realm of the same games: 1× is as good as the average, 2× twice as good.${few ? ' With few starts the figure is mostly luck.' : ''}`,
    h(
      'dl',
      { class: 'tiles' },
      kinds.map((one) =>
        h('div', {}, h('dt', {}, kindName(one.kind)), h('dd', {}, times(one.times)), h('small', {}, `${one.starts < FEW ? 'only ' : ''}${plural(one.starts, 'start')}`)),
      ),
    ),
  );
}

function results(ai, data) {
  const columns = [
    { title: 'Opponent', as: 'who', cell: (row) => aiLink(data.byId.get(row.id), row.id) },
    {
      title: 'Placed ahead',
      as: 'range',
      cell: (row) =>
        h(
          'span',
          { class: 'meter', role: 'img', 'aria-label': `ahead in ${share(row.ahead, row.games)} of games` },
          h('i', { style: `width:${(100 * row.ahead) / row.games}%;background:${colour(ai.family)}` }),
        ),
    },
    { title: 'Ahead', n: true, as: 'fact', cell: (row) => number(row.ahead) },
    { title: 'Level', n: true, as: 'fact', cell: (row) => number(row.level) },
    { title: 'Behind', n: true, as: 'fact', cell: (row) => number(row.games - row.ahead - row.level) },
  ];
  return table(columns, ai.against);
}

export function profileView(data) {
  const ai = data.byId.get(data.id);
  if (!ai) return { title: 'Unknown AI', nodes: [empty('No AI has this address. It may have been renamed.')] };
  const place = ranked(data).indexOf(ai) + 1;
  const children = data.ais.filter((one) => one.parents.includes(ai.id)).map((one) => one.id);
  const games = data.games.filter((game) => game.places.some(([id]) => id === ai.id));
  const videos = data.videos.filter((video) => video.ais.includes(ai.id) || games.some((game) => game.id === video.game));
  // The latest games, and every filmed one whatever its age.
  const listed = games.filter((game, i) => i < 15 || filmOf(game, data));
  const made = [ai.family, isGameAi(ai) ? 'the game’s own AI, the yardstick' : KINDS[ai.kind], ai.agent && `by ${ai.by ? `${ai.by} with ` : ''}${ai.agent}${ai.effort ? `, ${ai.effort} effort` : ''}`, ai.created && when(seconds(ai.created))];
  return {
    title: ai.name,
    nodes: [
      h(
        'section',
        { class: 'profile' },
        h('h2', {}, shield(ai.family, 34), ai.name, stateName(ai) && h('em', {}, stateName(ai))),
        h('p', { class: 'quiet' }, made.filter(Boolean).join(' · ')),
        ai.idea && h('p', { class: 'idea' }, ai.idea),
        ai.state !== 'duplicate' && ai.why && h('p', { class: 'why' }, ai.why),
        kin('Rewritten from', ai.parents, data),
        kin('Its descendants', children, data),
        facts(ai, place, data),
        h('p', { class: 'note' }, `Originality: 0% plays like another AI, 100% has nothing in common with any. Tokens leave out the cached ones.${anyone(data.ais, 'server_load') ? ' Server load: the work its play causes on the server; 1 is today’s AI.' : ''}`),
      ),
      ai.curve.length > 1
        ? section(
            'Its rating over time',
            'The shaded band is where the true rating lies nineteen times in twenty.',
            timeChart(`Rating of ${ai.name} over time`, [{ name: ai.name, colour: colour(ai.family), points: ai.curve }], { band: true }),
          )
        : null,
      places(ai),
      grounds(ai),
      videos.length ? section('Videos', null, videoCards(newestFilms(videos, 4, data), data)) : null,
      section(
        'Against the others',
        'How often it placed ahead in the ranked games they shared.',
        ai.against.length ? results(ai, data) : empty('It has not finished a ranked game yet.'),
      ),
      games.length ? section('Its latest games', plural(listed.length, 'game'), gameTable(listed, data, ai.id)) : null,
    ].filter(Boolean),
  };
}
