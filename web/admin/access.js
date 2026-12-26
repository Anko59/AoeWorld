// Access to the server's administration (docs/admin.md): the secret is typed
// once and sent in a request's body; the browser then holds a cookie that no
// script can read. Nothing here keeps, shows or logs the secret.

const NOTHING = { configured: false, access: false, watch: false };

/** `{ configured, access, watch }`: whether the server has a secret, whether this browser may administer it, and whether it may watch the match. */
export async function access() {
  try {
    const response = await fetch('/admin/session');
    return response.ok ? await response.json() : NOTHING;
  } catch (error) { return NOTHING; }
}

/** Shows a button only where there is an admin panel to open. */
export const offerPanel = button => access().then(({ configured }) => { button.hidden = !configured; });

let asking = null;

/** Asks for the secret until it is right or the person gives up; true with access. One form for all who ask. */
export function askAccess() {
  asking ??= ask().finally(() => { asking = null; });
  return asking;
}

async function ask() {
  const now = await access();
  if (now.access || !now.configured) return now.access;
  const dialog = document.createElement('dialog');
  dialog.className = 'admin-access';
  dialog.setAttribute('aria-labelledby', 'admin-access-title');
  // The field has no name: no form can ever put it into an address.
  dialog.innerHTML = `<form method="dialog">
    <h1 id="admin-access-title">Admin panel</h1>
    <label>This server's admin secret <input type="password" autocomplete="current-password" required autofocus></label>
    <p role="alert"></p>
    <button type="submit" class="button-primary">Open</button>
    <button type="button" data-part="cancel">Cancel</button>
  </form>`;
  document.body.append(dialog);
  const [input, note, submit] = ['input', 'p', 'button'].map(name => dialog.querySelector(name));
  return new Promise(resolve => {
    const done = granted => { dialog.remove(); resolve(granted); };
    dialog.addEventListener('cancel', event => { event.preventDefault(); done(false); });
    dialog.querySelector('[data-part="cancel"]').addEventListener('click', () => done(false));
    dialog.querySelector('form').addEventListener('submit', async event => {
      event.preventDefault();
      const secret = input.value;
      input.value = '';
      submit.disabled = true;
      note.textContent = '';
      try {
        const response = await fetch('/admin/session', { method: 'POST',
          headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ secret }) });
        if (response.ok) { done(true); return; }
        note.textContent = 'That is not the secret of this server.';
      } catch (error) { note.textContent = 'The server does not answer.'; }
      submit.disabled = false;
      input.focus();
    });
    dialog.showModal();
  });
}

/** This browser forgets its access. */
export const leaveAccess = () => fetch('/admin/session', { method: 'DELETE' });
