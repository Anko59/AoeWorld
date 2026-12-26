// The light page of the admin panel: no game client is loaded here.
import { mount } from './panel.js';

const root = document.querySelector('#overseer');
root.addEventListener('admin-fly', ({ detail: { x, y } }) => location.assign(`/?play=1&spectate=1#at=${Math.round(x)},${Math.round(y)}`));
root.addEventListener('admin-back', () => location.assign('/?play=1'));
mount(root).show();
