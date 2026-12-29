// Videos, the games worth a look, and the latest games.
import { ago, empty, h, number, plural, section, table } from './dom.js';
import { aiLink } from './shields.js';

const PAGE = 40;
const FILMS = 6;
const FILMED = 'film';
const STAGES = { duel: 'Duel', ffa4: '4 players', ffa8: '8 players', ffa20: '20 players' };
const ENDS = { last_standing: 'last one standing', relic: 'relic victory', cap: 'time ran out' };
let stage = '';
let shown = PAGE;

export const stageName = (name) => STAGES[name] ?? name.replace(/^ffa(\d+)$/, '$1 players');

/** What sets a game apart from one that starts anew on dry land. */
const special = (game) => [
  game.water && 'water to cross',
  game.from_minute > 0 && `started from a save at minute ${number(game.from_minute)}`,
];

function field(game, data, focus) {
  const seats = game.places.map(([id, place], i) =>
    h('li', { class: id === focus && 'focus' }, h('span', { class: 'medal' }, place), aiLink(data.byId.get(id), id), game.realms?.[i] && h('span', {}, game.realms[i])),
  );
  if (seats.length <= 4) return h('ol', { class: 'seats' }, seats);
  return [
    h('ol', { class: 'seats' }, seats.slice(0, 3)),
    h('details', {}, h('summary', {}, `and ${seats.length - 3} more`), h('ol', { class: 'seats' }, seats.slice(3))),
  ];
}

export const filmOf = (game, data) => data.videos.find((video) => video.game === game.id);

/** The newest films, and those that stand in no game's row. */
export const newestFilms = (videos, most, data) => {
  const inRow = new Set(data.games.map((game) => filmOf(game, data)));
  return videos.filter((video, i) => i < most || !inRow.has(video));
};

/** With a still nothing of the film loads until it is played; without one the start time makes phones draw its first picture. */
export const player = (video) =>
  h('video', {
    src: video.picture ? video.url : `${video.url}#t=0.001`,
    ...(video.picture && { poster: video.picture }),
    controls: true,
    preload: video.picture ? 'none' : 'metadata',
    playsinline: true,
    'aria-label': video.title,
  });

const link = (href, text) => h('a', { href }, text);

/** What the ground in the films is made from, as their licences ask (docs/geodata/licences.md). */
export const credit = () =>
  h(
    'p',
    { class: 'note credit' },
    'Water and heights, simplified for the game: ETOPO 2022 (NOAA), Natural Earth, HydroLAKES and HydroRIVERS (HydroSHEDS). Plant cover, simplified: ',
    link('https://doi.org/10.5281/zenodo.3526620', 'Potential biome v0.2'),
    ' by Tomislav Hengl (Zenodo 3526620), ',
    link('https://creativecommons.org/licenses/by-sa/4.0/', 'CC BY-SA 4.0'),
    '. Place names: GeoNames. ',
    link('https://github.com/Anko59/AoeWorld/blob/dev/docs/geodata/licences.md', 'Sources and licences'),
    ', among them ',
    link('https://creativecommons.org/licenses/by/4.0/', 'CC BY 4.0'),
    '.',
  );

/** The film of a game in the game's own row, loaded once it is opened. */
function film(game, data) {
  const video = filmOf(game, data);
  if (!video) return null;
  const open = (event) => {
    const box = event.currentTarget;
    if (box.open && !box.querySelector('video')) box.append(player(video), credit());
  };
  return h('details', { class: 'film', ontoggle: open }, h('summary', {}, 'Watch the film'), video.title && h('p', {}, video.title));
}

export function gameTable(games, data, focus) {
  const columns = [
    {
      title: 'Game',
      as: 'who',
      cell: (game) => [
        h('b', {}, game.map || 'Unnamed map'),
        h('small', {}, [stageName(game.stage), ...special(game), !game.ranked && 'a test, not ranked', ago(game.finished)].filter(Boolean).join(' · ')),
        game.engine && h('small', {}, `Engine ${game.engine.slice(0, 12)}`),
        game.notable && h('p', { class: 'why' }, game.notable),
        game.broke.length > 0 &&
          h('small', {}, h('em', {}, `Stopped working: ${game.broke.map((id) => data.byId.get(id)?.name ?? id).join(', ')}`)),
        film(game, data),
      ],
    },
    { title: 'Result', as: 'wide', cell: (game) => field(game, data, focus) },
    {
      title: 'Ended',
      as: 'fact',
      cell: (game) => [ENDS[game.end] ?? game.end, game.minutes ? ` after ${number(game.minutes)} min` : ''].join(''),
    },
  ];
  const rows = table(columns, games, 'games');
  if (!games.some((game) => game.realms?.some(Boolean))) return rows;
  return [rows, h('p', { class: 'note credit' }, 'Place names by ', link('https://www.geonames.org/', 'GeoNames'), ' · ', link('https://creativecommons.org/licenses/by/4.0/', 'CC BY 4.0'))];
}

export function videoCards(videos, data) {
  const cards = h(
    'div',
    { class: 'videos' },
    videos.map((video) => {
      const game = data.games.find((one) => one.id === video.game);
      const players = video.ais.length ? video.ais : [...new Set(game?.places.map(([id]) => id))].slice(0, 3);
      return h(
        'article',
        {},
        player(video),
        h('b', {}, video.title || game?.map),
        h('small', {}, [game?.map, game && stageName(game.stage), video.added && ago(video.added)].filter(Boolean).join(' · ')),
        h('div', { class: 'cast' }, players.map((id) => aiLink(data.byId.get(id), id))),
      );
    }),
  );
  return [cards, credit()];
}

export function gamesView(data) {
  const stages = [...new Set(data.games.map((game) => game.stage))];
  const notable = data.games.filter((game) => game.notable).slice(0, 12);
  const filmed = data.games.some((game) => filmOf(game, data));
  const recent = data.games.filter((game) => !stage || (stage === FILMED ? filmOf(game, data) : game.stage === stage));
  const pick = h(
    'label',
    {},
    'Show ',
    h(
      'select',
      {
        onchange: (event) => {
          stage = event.target.value;
          shown = PAGE;
          data.redraw();
        },
      },
      h('option', { value: '' }, 'every game'),
      filmed && h('option', { value: FILMED, selected: stage === FILMED }, 'games with a film'),
      stages.map((name) => h('option', { value: name, selected: name === stage }, stageName(name))),
    ),
  );
  return {
    title: 'Games and videos',
    nodes: [
      section('Videos', null, data.videos.length ? videoCards(newestFilms(data.videos, FILMS, data), data) : empty('No video yet. Important games are filmed in the real game and appear here.')),
      notable.length ? section('Games worth a look', null, gameTable(notable, data)) : null,
      section(
        'Latest games',
        data.games.length > 0 && `${plural(data.games_played, 'game')} played in all; the latest ${number(data.games.length)} are kept here.`,
        data.games.length
          ? [
              h('div', { class: 'controls' }, pick),
              gameTable(recent.slice(0, shown), data),
              recent.length > shown &&
                h(
                  'button',
                  {
                    type: 'button',
                    onclick: () => {
                      shown += PAGE;
                      data.redraw();
                    },
                  },
                  'Show more games',
                ),
            ]
          : empty('No game has finished yet.'),
      ),
    ].filter(Boolean),
  };
}
