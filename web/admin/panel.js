// The admin panel (docs/admin.md): shown on its own light page and over the map
// without fog. Hidden, it asks the server for nothing and holds nothing large.
import { start } from './app.js';
import { ask, realmsNow } from './data.js';
import { h } from './dom.js';
import { arrange, askCivilisations, askExtra, askGround, askHistory, askNow } from './load.js';

const NOW_MS = 5_000;
const HISTORY_MS = 60_000;

/** `root` gets the panel; a click on a place sends `admin-fly`, the way to the map without fog `admin-map` (with a place to begin at), the way back `admin-back`. */
export function mount(root) {
  let open = null;

  const send = (name, detail) => root.dispatchEvent(new CustomEvent(name, { detail, bubbles: true }));
  const go = (x, y) => (x === undefined ? send('admin-back') : send('admin-fly', { x, y }));

  const map = (x, y) => send('admin-map', { x, y });

  async function show() {
    if (open) return;
    const mine = open = { answers: {}, timers: new Set() };
    const live = () => open === mine;
    /** Again and again while the panel is open, never two at a time. */
    const every = (ms, work) => {
      const timer = setTimeout(async () => {
        mine.timers.delete(timer);
        if (!document.hidden) await work().catch(() => {});
        if (live()) every(ms, work);
      }, ms);
      mine.timers.add(timer);
    };
    root.classList.add('overseer');
    root.replaceChildren(h('p', { class: 'waiting', role: 'status' }, 'Reading the match…'));
    try {
      // The first question asks for the secret where it is needed; the others then have access.
      Object.assign(mine.answers, await askNow(realmsNow));
      const { map_hash: map, world } = mine.answers.now;
      const [ground, history, civilisations] = await Promise.all([askGround(map), askHistory(ask), askCivilisations(ask, world)]);
      if (!live()) return;
      Object.assign(mine.answers, history, civilisations);
      const redraw = () => { if (live()) mine.page.update(arrange(mine.answers)); };
      const extra = async view => {
        const answers = await askExtra(ask, view);
        if (live() && Object.keys(answers).length) { Object.assign(mine.answers, answers); redraw(); }
      };
      mine.page = start(root, { ground, go, map, opened: view => extra(view).catch(() => {}) });
      redraw();
      every(NOW_MS, async () => {
        if (mine.page.state.view !== 'world' || mine.page.state.running) return;
        Object.assign(mine.answers, await askNow(realmsNow));
        redraw();
      });
      every(HISTORY_MS, async () => {
        if (mine.page.state.running) return;
        Object.assign(mine.answers, await askHistory(ask), await askExtra(ask, mine.page.state.view));
        redraw();
      });
    } catch (error) {
      if (!live()) return;
      hide();
      root.classList.add('overseer');
      root.replaceChildren(h('div', { class: 'waiting', role: 'alert' }, h('p', {}, `The match could not be read: ${error.message}`), h('button', { type: 'button', onclick: show }, 'Try again')));
    }
  }

  function hide() {
    if (!open) return;
    for (const timer of open.timers) clearTimeout(timer);
    open.page?.stop();
    open = null;
    root.classList.remove('overseer');
    root.replaceChildren();
  }
  return { show, hide };
}
