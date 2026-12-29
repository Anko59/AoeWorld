// Every cursor of the game in one place: what each HUD code of the client means,
// which original cursor file draws each state, and the keyword shown to players
// without the art.

// Indexed by the codes of crates/client/src/village/presentation/cursor.rs:
// the value of #scene's data-command-cursor and, for work, data-gather-kind
// or data-unload-kind.
export const COMMANDS = ['', 'gather', 'move', 'forbidden', 'attack', 'hunt',
  'gather', 'gather', 'gather', 'gather', 'build', 'garrison', 'board',
  'relic-pickup', 'relic-drop', 'gather', 'gather', 'repair', 'unload', 'trade',
  'convert', 'rally', 'drop-off', 'drop-off', 'drop-off', 'drop-off'];
export const GATHER_KINDS = { 6: 'fish', 7: 'forage', 8: 'chop', 9: 'gold', 15: 'stone', 16: 'meat' };
export const UNLOAD_KINDS = { 22: 'food', 23: 'wood', 24: 'gold', 25: 'stone' };

const command = name => `#scene[data-command-cursor="${name}"]`;
const gather = kind => `${command('gather')}[data-gather-kind="${kind}"]`;
const unload = kind => `${command('drop-off')}[data-unload-kind="${kind}"]`;
// An armed order outranks whatever the pointer is over.
const armed = mode => `#scene#scene[data-order-mode="${mode}"]`;

// [selector, original file, keyword without art]. Later rows win.
const RULES = [
  ['#scene', 'default', 'default'],
  [command('move'), 'default', 'crosshair'],
  // The game has no forbidden cursor: the browser's sign says it.
  [command('forbidden'), null, 'not-allowed'],
  [command('attack'), 'attack', 'crosshair'],
  [command('hunt'), 'hunt', 'crosshair'],
  [command('convert'), 'convert', 'crosshair'],
  [command('gather'), 'gather', 'pointer'],
  [gather('fish'), 'fish', 'pointer'],
  [gather('forage'), 'gather', 'pointer'],
  [gather('chop'), 'chop', 'pointer'],
  [gather('gold'), 'mine_gold', 'pointer'],
  [gather('stone'), 'mine_stone', 'pointer'],
  [gather('meat'), 'gather_meat', 'pointer'],
  [command('drop-off'), 'action', 'pointer'],
  [unload('food'), 'food', 'pointer'],
  [unload('wood'), 'wood', 'pointer'],
  [unload('gold'), 'gold', 'pointer'],
  [unload('stone'), 'stone', 'pointer'],
  [command('build'), 'build', 'pointer'],
  [command('repair'), 'repair', 'pointer'],
  [command('garrison'), 'garrison', 'pointer'],
  [command('relic-drop'), 'garrison', 'pointer'],
  [command('relic-pickup'), 'action', 'grab'],
  [command('board'), 'board', 'pointer'],
  [command('unload'), 'unboard', 'pointer'],
  // No trade cursor either: the one for a generic action.
  [command('trade'), 'action', 'pointer'],
  [command('rally'), 'flag', 'crosshair'],
  [armed('move'), 'action', 'crosshair'],
  [armed('captain-pacify'), 'action', 'crosshair'],
  // A move onto ground nothing can stand on still says so.
  [`${armed('move')}[data-command-cursor="forbidden"]`, null, 'not-allowed'],
  [`${armed('captain-pacify')}[data-command-cursor="forbidden"]`, null, 'not-allowed'],
  [armed('attack-move'), 'attack_move', 'crosshair'],
  [armed('patrol'), 'patrol', 'crosshair'],
  [armed('build'), 'build', 'crosshair'],
  [armed('unload'), 'unboard', 'crosshair'],
  // Placing a role, or the men of "Train units here", is naming a gather point.
  [armed('role'), 'flag', 'crosshair'],
  ['html.units-here-armed #scene#scene', 'flag', 'crosshair'],
  ['#minimap-map', 'default', 'crosshair'],
  ['#minimap-map.flare-cursor', 'flare', 'cell'],
];
export const CURSOR_FILES = [...new Set(RULES.map(rule => rule[1]).filter(Boolean))];

// The pointer over the menus, dragging included, once there is art for it. Text
// fields keep their caret and the map picker's corners their resize arrows.
const MENUS = ':is(html, body, body *):not(#scene, #minimap-map, #minimap-map *, .locator-corner, textarea, '
  + 'input:not([type=range], [type=checkbox], [type=radio], [type=color], [type=button], [type=submit]))';

// One cursor as CSS without its keyword. The 48-pixel art is drawn at the size
// of the 32-pixel one, so that a scaled screen gets its pixels; the hot spot is
// therefore the small one's.
function image(small, large, crop) {
  const usable = art => Array.isArray(art?.hot) && art.width <= 48 && art.height <= 48
    && art.hot.every((at, axis) => Number.isInteger(at) && at >= 0 && at < [art.width, art.height][axis]);
  if (!usable(small)) return null;
  const base = crop(small)?.toDataURL();
  if (!base) return null;
  const hot = small.hot.join(' ');
  const sharp = usable(large) && large.width > small.width ? crop(large)?.toDataURL() : null;
  if (sharp) {
    const set = `image-set(url("${base}") 1x, url("${sharp}") ${large.width / small.width}x) ${hot}`;
    if (CSS.supports('cursor', `${set}, auto`)) return set;
  }
  return `url("${base}") ${hot}`;
}

let sheet;
// `art` is the pack's cursor catalog and `crop` cuts one of its entries into a
// canvas. Without them every state keeps its keyword.
export function installCursors(art, crop) {
  const root = document.documentElement.style;
  const drawn = new Set();
  for (const file of CURSOR_FILES) {
    const value = art ? image(art[`${file}-32`], art[`${file}-48`], crop) : null;
    if (!value) continue;
    root.setProperty(`--pointer-${file}`, value);
    drawn.add(file);
  }
  const cursor = (file, keyword) => drawn.has(file) ? `var(--pointer-${file}), ${keyword}` : keyword;
  const rules = RULES.map(([selector, file, keyword]) => `${selector} { cursor: ${cursor(file, keyword)}; }`);
  if (drawn.has('default')) rules.push(`${MENUS} { cursor: ${cursor('default', 'default')} !important; }`);
  sheet ??= document.head.appendChild(document.createElement('style'));
  sheet.dataset.cursors = String(drawn.size);
  sheet.textContent = rules.join('\n');
}
