// The AI level of each opponent, or the mix of the best (docs/ai-league.md). The server lists levels only
// when there are two to choose from; until then this shows and sends nothing.
const storageKey = 'aoeworld.skirmish-levels';
const el = id => document.getElementById(id);
const names = { light: 'Light', middle: 'Middle', heavy: 'Heavy', mix: 'Mix of the best' };
// Millionths of a second of computing per decision (docs/ai-league.md).
const thinking = { light: 600, middle: 1200, heavy: 25000 };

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
  const mixed = new Option('Different ones', 'mixed');
  mixed.disabled = true;
  let offered = [];
  let usual;
  let choices = readChoices();

  const count = () => opponents.disabled ? 0
    : Math.max(0, Math.min(Number(opponents.max), Math.trunc(Number(opponents.value))));
  const chosen = seat => (offered.includes(choices[seat]) ? choices[seat] : null);
  // The server says which level plays a seat without a choice.
  const shown = seat => chosen(seat) ?? usual;
  const save = () => {
    try { sessionStorage.setItem(storageKey, JSON.stringify(choices)); } catch { /* Keep them in memory. */ }
  };
  function fill(select) {
    select.replaceChildren(...offered.map(level => new Option(names[level], level)));
  }
  function drawAll() {
    const values = new Set(Array.from({ length: count() }, (_, seat) => shown(seat)));
    mixed.hidden = values.size < 2;
    all.value = values.size > 1 ? mixed.value : [...values][0] ?? usual ?? '';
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
        choices[seat] = select.value;
        save();
        drawAll();
      });
      label.append('AI player ' + (seat + 1), select);
      rows.append(label);
    }
    drawAll();
  }

  all.addEventListener('change', () => {
    choices = Array(Number(opponents.max)).fill(all.value);
    save();
    [...rows.querySelectorAll('select')].forEach((select, seat) => { select.value = shown(seat); });
    drawAll();
  });
  const observer = new MutationObserver(updateRows);
  observer.observe(opponents, { attributes: true, attributeFilter: ['disabled', 'max'] });
  opponents.addEventListener('input', updateRows);

  return {
    // `levels`, `usual_level` and `mix` of `GET /skirmish`: lightest first, or nothing.
    available(levels, level, mix) {
      offered = levels ?? [];
      usual = level ?? offered[0];
      fill(all);
      all.append(mixed);
      const times = offered.filter(level => thinking[level]).map(level => `${names[level].toLowerCase()} up to ${thinking[level]}`);
      el('opponent-levels-note').textContent = 'How long a computer player may think before each decision, '
        + `in millionths of a second: ${times.join(', ')}. It is computing time, not difficulty.`
        + (mix?.length ? ` Mix of the best: the strongest AIs of the tournament, each as often as the others: ${mix.join(', ')}.` : '');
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
