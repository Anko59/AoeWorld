// The admin panel's answers from the server. Without access the secret is
// asked for once and the question repeated.
import { askAccess } from './access.js';
import { watching } from '/interface/spectate/request.js';

/** The JSON at `path`; throws with the server's words when it has none. */
export async function ask(path, options) {
  let response = await fetch(path, options);
  if (response.status === 403 && await askAccess()) response = await fetch(path, options);
  if (!response.ok) throw new Error(await response.text() || `the server answered ${response.status}`);
  return response.json();
}

/** Every realm as it stands now, in the colours this browser's player sees;
 * over a watched map in every realm's own. */
export async function realmsNow() {
  const { colours } = await import('/start/views.js');
  const own = colours.findIndex(([name]) => name === localStorage.getItem('aoeworld.player-colour'));
  return ask(own < 0 || watching() ? '/spectate' : `/spectate?colour=${own}`);
}
