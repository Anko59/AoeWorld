// The menu's way into and out of watching the server's match (docs/spectator.md).

// A spectator who left asked for the menu, once: a later reload resumes again.
export function menuAsked() {
  const address = new URL(location.href);
  if (address.searchParams.get('menu') !== '1') return false;
  address.searchParams.delete('menu');
  history.replaceState(history.state, '', address);
  return true;
}

export function initWatchGame(button) {
  button.addEventListener('click', () => location.assign('/?play=1&spectate=1'));
  // Enabled while the server lets its match be watched; asked at each menu.
  return () => {
    button.disabled = true;
    fetch('/spectate').then(response => { button.disabled = !response.ok; }, () => {});
  };
}
