// The light page of the admin panel: no game client is loaded here.
import { mount } from './panel.js';

const root = document.querySelector('#overseer');
const look = ({ detail: { x, y } }) => location.assign(`/?play=1&spectate=1#x=${Math.round(x)}&y=${Math.round(y)}&zoom=.6`);
root.addEventListener('admin-fly', look);
root.addEventListener('admin-map', look);
root.addEventListener('admin-back', () => location.assign('/?play=1'));
mount(root).show();
