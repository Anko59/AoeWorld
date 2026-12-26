// The menu's way into and out of watching the server's match (docs/spectator.md).
import { access } from '/admin/access.js';

// A spectator who left asked for the menu, once: a later reload resumes again.
export function menuAsked() {
  const address = new URL(location.href);
  if (address.searchParams.get('menu') !== '1') return false;
  address.searchParams.delete('menu');
  history.replaceState(history.state, '', address);
  return true;
}

// The panel takes this page's place: a second full game page beside the first
// would hold the whole match twice.
export const openPanel = () => location.assign('/admin/');

export function initWatchGame(button, panel) {
  panel.addEventListener('click', openPanel);
  button.addEventListener('click', () => location.assign('/?play=1&spectate=1'));
  // Enabled while the server lets its match be watched; asked at each menu.
  return async () => {
    button.disabled = true;
    const { configured, watch } = await access();
    panel.hidden = !configured;
    button.disabled = !watch;
  };
}
