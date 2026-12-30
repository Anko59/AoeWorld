// Videos, the games worth a look, and the latest games.
import { ago, empty, h, number, plural, s, section, table } from './dom.js';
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

const RECENT = 100;
// The coastlines in half degrees from 180 W 85 N: Natural Earth 1:10m land (public domain), simplified.
const LAND =
  'M441 193l0 8-12 8 2 9-6 4 0 5-5 5-9 6-14 1-13-33 4-14-3-10 1 0-9-11 3-1 0-8-8-1-4-4-23 4-10-6-5-9-4-1 3-2-4-3 3-5-2-9 22-28 8 2 23-5 3 1-1 7' +
  ' 17 6 5-5 23 4 3-2 3-10-17 1 2-1-5-3 2 0-2-3 15-4 10 2 6-1-10-7 6-5-9 2 3 2-5 2-5-6-8 10 3 3-13 1 3 5-3 3-3-3 4 0-4-1-3-7-13-8-1 4 12 8-3-1-' +
  '2 5-1-4-13-9-12 3-10 13-14-1 0-12 14-1 3-3-2-4-6-3 10-2 10-8 9 0-4-5 4-2-3 0 4-1-1 6 9 2-1-1 14-2 1-5 6 0-2-3 13-2-17-1 0-5 8-4-6-2-10 7-1 4' +
  ' 4 1-6 3 0 5-6 1-5-9-5 4-5-1 2-2-3 0 4-2-4-1 5 0-5 0 4-2-4 0 12-3-3-1 12-6-1-2 26-6 0 2 6-1-5 1 2 1 23 4-5 3-13-2 11 6-2-2 8 1-2-2 5-2 4 1-1' +
  '-5 6 1-3 1 3 2 15-5-2 1 13 0 3-3 15 4 1-2-4-1-1-3 7-4 6 1-2 2 3 6-4 4-5-1 6 2 5-6 9 3-10-3 1-3-3-2 4-3 4 4 4 0-6-2 15 1-3 2 2 1 1-3-6-4 13-1' +
  '-2 1 2 1-2-1 3-1-4-1 3-1 25-2-1-1 11-2 19 3-18 6 12-1-2-1 6 0 2 3-1-2 18 1 4-2 10 2-4 1 7 4 3-3 15 1-2-1 3-2 37 4 4 5 6-3 13 3 0-3 19 2 0 8-' +
  '11 1 6-1 4 5-5-1-13 6-14 0-3 4 3 4-14 10-2-9 2-4 18-10-11 4 1-3-7 1-6 3 2 2-24-1-16 9 13 3-3 10-10 10-6 0-9 8 4 5-1 4-5 1 1-5-5-2 2-1-2-3-7 ' +
  '3 3-4-3-1-7 4 3 4 7-1-7 5 6 7-5-2 5 3-4 2 4 1-11 13-6 0-6 5-2-3-6 2-2 4 7 7 0 8-8 6 0-3-10-7-2 8 8 9 2 7-5-3-6-10-2-17-1-2-6 3 0-7-7-8-1 3-4' +
  '-1-15 14-2 13-4 2-8-16-1-13-5 3-3-3 3-1-3 0-5-5-17 0-2-3-7 1-7-7-4 0 6 11 1-3 0 3 5 1 5-5 0 4 7 4-10 11-22 9-3-10-16-21 1-3-2 4-3-5 14 30 8 ' +
  '5-2 2 4 2 14-3-7 15-18 18zM247 243l-3 4-9 1 0 4-5 0 3 4-3-1-1 5-4 2 3 4-6 4-1 3 2 2-6 3-2-1 2-2-4 1 4-1-4 0 2-1-3-1-1-7 3 0-5-3 4 0 2-4-2-14' +
  ' 4-8 3-27-3-5-9-6-10-17 3-7-3-3 8-10-1-8-3-2-4 4-9-6-4-7-32-10-4-3-1-6-18-18 11 18-5-3-6-6 2-2-7-9-6-3-4-6 2-1-3 0-3-5 3-11-3-5 4 3-1-5-10-3' +
  ' 2-4-3 1 0-3-4-1 2-2-5 0 1-1-5-5-27-6-9 4 5-4-18 11-10 2 12-5 1-3-10 1 0-4-7 0 4-1-5-2 10-5-14-2 16-2-14-4 21-6 43 6-2-1 13-2-7 3 10-4 28 4-' +
  '2 1 10 0 6 3-2-3 5-1-6 0 23 2-2-2 4 0 0 4 1-3 4-1-6-3 4-4 6 4-3 1 5 0-2 0 2 2 5-1 1 4 6-4-2-2 8 2-2 1 2 3-7 0 3 2-16 0 9 2-6 3-8-1 7 2-6 1-3' +
  ' 7 4 1 0 3 21 4 3 8 4 0-2-7 7-4-4-4 2-2 0-6 16 3-3 2 6 3-3 1 7-1 3-4 8 11 6 1-6 2 9 0-2 4-19 2-16 10 18-8 3 2-6 1 12 5-9 4-1-2 5-2-7 1-7 4 1' +
  ' 3-8 0-4 9 0-5-1 3-1-2 3 6-2-1 0 3-10 7 2 13-7-10-12-1 1 3-9-2-8 5 0 10 7 9 6-1 3-5 6-1-4 11 11 2-1 7 4 5 6-1 4 3 3-5 8-4 0 7 3-6 4 3 12 0-2' +
  ' 1 12 9 5-1 7 4 2 6-5 5 3-1 3 3 4-4 5 2 0 4 10-1 9 4 1 7-8 8-4 19-15 7-1 6-6 7 1-4-5 9-8 0 0-4-1 4zM628 235l-10-2-26 7-6-18 2 1-1-8 15-6 10-' +
  '11 7 2 2-5 5-1-2-2 9 2-2 6 10 5 4-14 8 17 13 13 0 12-6 12-7 3-3-2-3 2-6-2-5-8-2 3 2-6-4 5zM279 5l-13-1 51 1-23 1 24 0-6 3 25-2-19 2 10 0-8 1' +
  ' 2 2-6 3 7 2-8 0 6 2-6 1 7 1-17 3 5 0-5 0 11 3 1 2-14-3 6 1-6 3 13 0-21 3-4 4-13 3 1 3-5 1 1 5-4 1-3-2 2 0-9-1-4-5 3 0-4 0 4-2-4 2 2-2-3-1 4' +
  ' 0-6-1 7-2-7 2 3-2-4 0 7 0-7-1 8 0-7 0 7-1-7-1 7-1 0-2-9-1 8 0-5-2 3 0-8 0 2-2-8-6-20-1-6-2 11-1-14-1 14-2 4-2-7-1 12-3zM214 37l0-3-7-1 2-1-' +
  '7-3-14 1-8-4 10-4-3 3 3 2-4 1 4 0-2-2 4 0-3-2 3 0-3 0 8-1 3 2-2 1 12-1-3 1 12 2-2 2 6-1-4 1 5-1-4 2 17 6-4 3-4-2 2-1-9 1 9 4-1 3-8-3 6 4-15-' +
  '5-10 0 6 0zM238 5l-34 6 7 1-9 0 9 1-15 2 9 1-7 2-17-1 6-1-3-2 11 0-9-1 11-1-10-3 12 2-5-2 13-2-17 2-3 0 8-1-19-1 33-2-3-1zM638 184l-10-8-2 2' +
  '-2-2 4-2-6-2 6-1 2 6 6-4 13 5 13 12-7 0-6-5-7 3-4-1zM599 159l-5 4 4 5-2 0-4 9-11-1-2-10 4 1 11-11zM158 30l-24 3-9-3 12-1-15-3 9-3 14 4-2-3 3' +
  '-1zM449 211l0-9 7-2 3-6 2 7-7 19-6 0-2-5zM562 166l10 10-1 6-6-4-15-19 5 1zM353 57l10 8-2 2 2 1-14 2 6-4-5 1 5-4-1-3-4 0 0-2-2 1 0-5 6-1-3 2 ' +
  '5 0zM627 101l-5 1 15-7 6-8 1 4-3 9-7 0-2 3-1-2zM0 32l11 5 10 1-7 1 0 3-11-5-3 3zM331 37l1 3-9 3-8-1 2-1-5-1 5-1-6 0zM129 23l-15 5-6-2 4-4-2-' +
  '1zM167 10l6-3 17 4-14 3-5-2 8 0zM201 20l-24 1-3-4-8 0zM705 257l-6 6-6-1 13-11 3 1zM400 13l-7 4-5-2 6-1-7 0 8-1-9 1-5-3 22 1zM474 21l-3-1 27-' +
  '3-25 7-6-2zM600 172l2-5 8 0-1 2-9 1 1 3 6-1-4 2 3 5-3 0-2-4-2 6-1-5zM149 19l-14 2-4 0 7-1-13-1 5-2 12 2-3-2 3-1zM255 75l-2 2-1-3-3 2 2-1-10-' +
  '1 7-7-2 4 7 0-1 3zM714 249l-5 4 1-3-2-1 2-5-5-5 4 5 8 1zM348 63l-1 3-8 0 3-1-2 0 2-1-2-2 3-2 5 0zM580 186l-10-2 12-1 7 4zM645 61l5 12-3-2-2 ' +
  '3 2 3-3 1zM212 129l-7 1 1-1-10-4-6 1 9-2zM167 25l-4 2-9-3 10-2-1 2zM605 133l-2 6 5 6-7-3-1-3 1-6zM652 83l-6 3-6-1 4-6zM463 26l10-2-3 2 5 3zM' +
  '200 42l-14 1 3-5z';
const point = (lon, lat) => [(lon + 180).toFixed(1), (85 - lat).toFixed(1)];

const land = () => s('path', { d: LAND, fill: 'var(--hair)', transform: 'scale(0.5)' });

/** The latest games on the world, a dot for each map, larger the more were played on it. */
function worldMap(data) {
  const counts = new Map();
  for (const game of data.games.slice(0, RECENT))
    if (data.places?.[game.map]) counts.set(game.map, (counts.get(game.map) ?? 0) + 1);
  if (!counts.size) return null;
  const dot = ([name, count]) => {
    const [lat, lon] = data.places[name];
    const [cx, cy] = point(lon, lat);
    const size = { cx, cy, r: (1.5 + Math.sqrt(count) / 2).toFixed(1), fill: 'var(--ink)', 'fill-opacity': '0.7' };
    return s('circle', size, s('title', {}, `${name}: ${plural(count, 'game')}`));
  };
  const games = [...counts.values()].reduce((sum, count) => sum + count, 0);
  const label = `World map of the latest games: ${[...counts.keys()].join(', ')}`;
  const picture = { viewBox: '0 0 360 145', width: '100%', style: 'max-width: 720px', role: 'img', 'aria-label': label };
  return section('Where they were played', `The latest ${plural(games, 'game')}.`, s('svg', picture, land(), [...counts].map(dot)));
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
      worldMap(data),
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
