// The AI level of each opponent (docs/ai-league.md). The server lists levels only
// when there are two to choose from; until then this shows and sends nothing.
const storageKey = 'aoeworld.skirmish-levels';
const el = id => document.getElementById(id);
const names = { light: 'Light', middle: 'Middle', heavy: 'Heavy' };
// Thousandths of a second of computing per decision (docs/ai-league.md).
const thinking = { light: 3, middle: 10, heavy: 25 };

const readChoices = () => {
  try {
    const saved = JSON.parse(sessionStorage.getItem(storageKey));
    if (Array.isArray(saved)) return saved;
  } catch { /* The setup still works without storage. */ }
  return [];
};

export function initLevels() {
  const panel = el('opponent-levels');
  if (!panel) return { available() {}, selection: () => undefined };
  const opponents = el('start-opponents');
  const all = el('all-levels');
  const rows = el('opponent-level-rows');
  const mixed = new Option('Mixed', 'mixed');
  mixed.disabled = true;
  let offered = [];
  let choices = readChoices();

  const count = () => opponents.disabled ? 0
    : Math.max(0, Math.min(Number(opponents.max), Math.trunc(Number(opponents.value))));
  // What a seat without a choice plays: a listed level, or today's AI.
  const fallback = () => offered.find(option => option.today)?.level ?? '';
  const chosen = seat => (offered.some(option => option.level === choices[seat]) ? choices[seat] : null);
  const shown = seat => chosen(seat) ?? fallback();
  const save = () => {
    try { sessionStorage.setItem(storageKey, JSON.stringify(choices)); } catch { /* Keep them in memory. */ }
  };
  function fill(select) {
    const options = offered.map(({ level }) => new Option(names[level], level));
    if (!fallback()) options.unshift(new Option('Today\u2019s AI', ''));
    select.replaceChildren(...options);
  }
  function drawAll() {
    const values = new Set(Array.from({ length: count() }, (_, seat) => shown(seat)));
    mixed.hidden = values.size < 2;
    all.value = values.size > 1 ? mixed.value : [...values][0] ?? fallback();
  }
  function updateRows() {
    const seats = offered.length < 2 ? 0 : count();
    panel.hidden = !seats;
    while (rows.children.length > seats) rows.lastElementChild.remove();
    for (let seat = rows.children.length; seat < seats; seat++) {
      const label = document.createElement('label');
      label.className = 'opponent-level';
      const select = document.createElement('select');
      select.setAttribute('aria-label', 'Level of AI player ' + (seat + 1));
      fill(select);
      select.value = shown(seat);
      select.addEventListener('change', () => {
        choices[seat] = select.value || null;
        save();
        drawAll();
      });
      label.append('AI player ' + (seat + 1), select);
      rows.append(label);
    }
    drawAll();
  }

  all.addEventListener('change', () => {
    choices = Array(Number(opponents.max)).fill(all.value || null);
    save();
    [...rows.querySelectorAll('select')].forEach((select, seat) => { select.value = shown(seat); });
    drawAll();
  });
  const observer = new MutationObserver(updateRows);
  observer.observe(opponents, { attributes: true, attributeFilter: ['disabled', 'max'] });
  opponents.addEventListener('input', updateRows);

  return {
    // `levels` is what `GET /skirmish` lists: [{ level, today }], or nothing.
    available(levels) {
      offered = levels ?? [];
      fill(all);
      all.append(mixed);
      const times = offered.map(({ level }) => `${names[level].toLowerCase()} up to ${thinking[level]}`);
      el('opponent-levels-note').textContent = 'How long a computer player may think before each decision, '
        + `in thousandths of a second: ${times.join(', ')}. It is computing time, not difficulty.`;
      rows.replaceChildren();
      updateRows();
    },
    selection(seats) {
      if (offered.length < 2) return undefined;
      const levels = Array.from({ length: seats }, (_, seat) => chosen(seat));
      return levels.some(Boolean) ? levels : undefined;
    },
  };
}
