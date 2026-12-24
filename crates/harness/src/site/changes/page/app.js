// The merged pull requests: loads older entries as they are needed, and shows
// those that match the search and the switches. The entries come as HTML made
// and escaped by the site build (crates/harness/src/site/changes).
const STEP = 12;
const list = document.getElementById('entries');
const more = document.getElementById('more');
const state = document.getElementById('state');
const words = document.getElementById('words');
const film = document.getElementById('film');
const area = document.getElementById('area');
const form = document.getElementById('find');
const total = state.textContent;

const known = new Map();
let parts = Number(list.dataset.parts), shown = STEP, turn = 0, failed = false;

function keep(root) {
  for (const entry of root.querySelectorAll('article')) {
    if (known.has(entry.id)) continue;
    const time = entry.querySelector('time'), at = new Date(time.dateTime);
    time.textContent = at.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
    known.set(entry.id, { entry, text: entry.textContent.toLowerCase(),
      day: at.toLocaleDateString('en-GB', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }) });
  }
}

// The next older hundred; two callers at once share one request.
let loading = null;
function load() {
  loading ??= (async () => {
    try {
      const answer = await fetch(`changes/${parts - 1}.html`);
      if (!answer.ok) throw new Error(answer.status);
      const holder = document.createElement('template');
      holder.innerHTML = await answer.text();
      keep(holder.content);
      parts--; failed = false;
    } catch { failed = true; }
    loading = null;
  })();
  return loading;
}

function matches() {
  const asked = words.value.toLowerCase().split(/\s+/).filter(Boolean);
  return [...known.values()].filter(({ entry, text }) =>
    (!area.value || entry.dataset.area === area.value) && (!film.checked || 'film' in entry.dataset)
    && asked.every((word) => text.includes(word)));
}

function draw(found) {
  const nodes = [];
  let day = '';
  for (const item of found.slice(0, shown)) {
    if (item.day !== day) {
      const title = document.createElement('h2');
      title.className = 'day'; title.textContent = day = item.day;
      nodes.push(title);
    }
    nodes.push(item.entry);
  }
  // Entries already in place stay untouched, so a playing film plays on.
  nodes.forEach((node, at) => {
    const here = list.children[at];
    if (here === node || (node.className === 'day' && here?.className === 'day' && here.textContent === node.textContent)) return;
    list.insertBefore(node, here ?? null);
  });
  while (list.children.length > nodes.length) list.lastElementChild.remove();
}

async function show() {
  const mine = ++turn;
  const filtered = words.value.trim() || film.checked || area.value;
  for (;;) {
    const found = matches(), enough = found.length > shown;
    draw(found);
    more.hidden = !enough && !parts;
    more.textContent = failed ? 'Try again' : 'Show more';
    const last = [...known.values()].at(-1)?.day;
    if (failed) state.textContent = 'Older entries did not load.';
    else if (!filtered) state.textContent = total;
    else if (parts && enough) state.textContent = 'Newest matches first';
    else if (parts) state.textContent = `Searching, back to ${last}`;
    else state.textContent = found.length ? `${found.length} found` : 'Nothing found';
    if (enough || !parts || failed) return;
    await load();
    if (mine !== turn) return;
  }
}

function restart() { shown = STEP; failed = false; show(); }
form.addEventListener('submit', (event) => { event.preventDefault(); words.blur(); });
form.addEventListener('input', restart);
more.addEventListener('click', () => { if (!failed) shown += STEP; failed = false; show(); });

keep(list);
draw(matches());
