// Fits the selected-unit icons into the room the panel has, so the selection
// never scrolls and never clips. The container's size comes from CSS and not
// from its tokens; this picks the largest square token that fits every icon.
// When even the smallest comfortable token cannot hold one icon per unit,
// identical units share one icon with a count (click selects that whole type).
const GAP = 3, BIGGEST = 72, SMALLEST = 28, TINIEST = 12;
// Largest size in [low, high] where `count` squares fit in width x height, else 0.
export function tokenSize(width, height, count, high = BIGGEST, low = SMALLEST, gap = GAP) {
  // One pixel of slack: layout widths are rounded, and a row that fits exactly would wrap.
  for (let size = high; size >= low; size--) {
    const columns = Math.floor((width - 1 + gap) / (size + gap)), rows = Math.floor((height - 1 + gap) / (size + gap));
    if (columns > 0 && rows > 0 && columns * rows >= count) return size;
  }
  return 0;
}
// units: [{ id, kind, name, tint }], icon(kind, tint) -> html.
export function groupUnits(units) {
  const groups = new Map();
  for (const unit of units) {
    const key = `${unit.kind}|${unit.tint ?? ''}`, group = groups.get(key);
    if (group) group.count++; else groups.set(key, { ...unit, count: 1 });
  }
  return [...groups.values()];
}
const states = new WeakMap();
export const escapeMarkup = value => String(value).replace(/[&<>"']/g, c =>
  ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const token = (unit, html, count) => {
  const name = escapeMarkup(unit.name ?? unit.kind);
  const label = count ? `${name} x${count}` : name;
  return `<button type="button" class="unit-token${count ? ' unit-group' : ''}" data-unit-id="${unit.id}"${count ? ` data-count="${count}"` : ''} title="${label}" aria-label="${label}">${html}${count ? `<b class="token-count" aria-hidden="true">${count}</b>` : ''}</button>`;
};
function layout(container, state) {
  const width = container.clientWidth, height = container.clientHeight;
  if (!state.units.length) { container.replaceChildren(); state.mode = ''; return; }
  if (width <= 0 || height <= 0) return;
  const minimum = parseFloat(getComputedStyle(container).getPropertyValue('--selection-tile-min')) || SMALLEST;
  let size = tokenSize(width, height, state.units.length, BIGGEST, minimum), mode = 'units';
  if (!size && state.unitsOnly) {
    // Beside army stacks, a group token would only repeat a stack.
    if (state.mode !== 'none') { container.replaceChildren(); state.mode = 'none'; }
    container.dataset.layout = 'none';
    return;
  }
  if (!size) {
    mode = 'groups'; state.groups ??= groupUnits(state.units);
    size = tokenSize(width, height, state.groups.length, BIGGEST, TINIEST) || TINIEST;
  }
  container.style.setProperty('--token', `${size}px`);
  container.dataset.layout = mode;
  if (state.mode === mode) return;
  state.mode = mode;
  const html = new Map(), icon = unit => {
    const key = `${unit.kind}|${unit.tint ?? ''}`;
    if (!html.has(key)) html.set(key, state.icon(unit.kind, unit.tint));
    return html.get(key);
  };
  container.innerHTML = (mode === 'groups' ? state.groups.map(unit => token(unit, icon(unit), unit.count)) : state.units.map(unit => token(unit, icon(unit)))).join('');
}
export function renderSelectionIcons(container, units, icon, unitsOnly = false) {
  let state = states.get(container);
  if (!state) {
    state = { units: [], groups: null, mode: '', icon };
    states.set(container, state);
    new ResizeObserver(() => layout(container, state)).observe(container);
  }
  state.units = units; state.groups = null; state.mode = ''; state.icon = icon; state.unitsOnly = unitsOnly;
  delete container.dataset.layout; // a hidden "none" strip must be measurable again
  layout(container, state);
}
// Keeps a run of same-size tokens (garrison, training queue) inside its
// container as tokens come and go and the container changes size. The
// container's size comes from CSS; `--token` is the largest size that fits.
export function autoFit(container, high = 30) {
  const fit = () => {
    const width = container.clientWidth, height = container.clientHeight, count = container.children.length;
    if (width <= 0 || height <= 0 || !count) return;
    const size = tokenSize(width, height, count, high, TINIEST, 2) || TINIEST;
    container.style.setProperty('--token', `${size}px`);
  };
  new ResizeObserver(fit).observe(container);
  new MutationObserver(fit).observe(container, { childList: true });
  fit();
}
