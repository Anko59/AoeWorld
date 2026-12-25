// Which reports share a pin, and where the markers of those outside the screen
// stand. Pure geometry, no DOM. A marker points along the line from the middle of
// the screen to its report, as far out as the panels leave room.
const MARGIN = 26, STEP = 8;
// What a marker paints around its arrow, and the label beside it.
const ARROW = 11, GAP = 14, ABOVE = 11, BELOW = 13;

const overlap = (a, b) => a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];

// "1, 3. Under attack · 2. Sighted"
export function edgeText(members) {
  const kinds = new Map();
  for (const { rank, words } of members) (kinds.get(words) ?? kinds.set(words, []).get(words)).push(rank);
  return [...kinds].map(([words, ranks]) => `${ranks.join(', ')}. ${words}`).join(' · ');
}

function stand(marker, width, height, panels, measure) {
  const [{ x, y }] = marker.members, dx = x - width / 2, dy = y - height / 2;
  const reach = Math.min((width / 2 - MARGIN) / Math.abs(dx || 1e-6), (height / 2 - MARGIN) / Math.abs(dy || 1e-6));
  const length = Math.hypot(dx, dy) || 1, wide = measure(marker.text = edgeText(marker.members));
  // The label lies towards the middle of the screen.
  marker.left = dx > 0; marker.angle = Math.atan2(dy, dx);
  const at = far => {
    const px = width / 2 + dx / length * far, py = height / 2 + dy / length * far;
    return [px, py, marker.left ? [px - GAP - wide, py - ABOVE, px + ARROW, py + BELOW] : [px - ARROW, py - ABOVE, px + GAP + wide, py + BELOW]];
  };
  let spot = at(reach * length);
  for (let far = reach * length; far > 0; far -= STEP) {
    const next = at(far);
    if (!panels.some(panel => overlap(next[2], panel))) { spot = next; break; }
  }
  [marker.x, marker.y, marker.box] = spot;
}

// Symbols that would cover each other are one that stands for all of their
// reports, newest first. `stand` gives a symbol its text and box. A joined symbol
// is wider, so it may now meet another one: each time there is one symbol less,
// so this ends.
function join(reports, stand) {
  const symbols = [];
  for (const report of reports) {
    let current = { members: [report] };
    for (;;) {
      stand(current);
      const at = symbols.findIndex(held => overlap(held.box, current.box));
      if (at < 0) break;
      const [other] = symbols.splice(at, 1);
      current = { members: [...other.members, ...current.members].sort((a, b) => a.rank - b.rank) };
    }
    symbols.push(current);
  }
  return symbols;
}

// Pins stand at their newest report. reports: { id, rank, x, y } in CSS px, newest
// first; measure(text): the width of the badge with the numbers.
export const joinPins = (reports, measure) => join(reports, pin => {
  const [{ x, y }] = pin.members;
  Object.assign(pin, { x, y, text: pin.members.map(({ rank }) => rank).join(', ') });
  // The teardrop, and the badge at its upper right.
  pin.box = [x - 14, y - 40, x + Math.max(14, 4 + measure(pin.text)), y + 2];
});

// reports: { id, rank, words, x, y } in CSS px, all outside the screen, newest
// first; panels: [left, top, right, bottom]; measure(text): the label's width.
export const edgeMarkers = (reports, width, height, panels, measure) =>
  join(reports, marker => stand(marker, width, height, panels, measure));
