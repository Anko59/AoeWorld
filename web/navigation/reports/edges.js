// Which reports share a pin, and where the markers of those outside the screen
// stand. Pure geometry, no DOM. A marker points along the line from the middle of the screen to its report, as
// far out as the panels leave room; markers that would cover each other are one
// marker that names all of its reports.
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

// Pins that would cover each other are one pin, at the newest report, that wears
// all of their numbers. reports: { rank, x, y } in CSS px, newest first.
const PIN = [30, 40];
export function joinPins(reports) {
  const pins = [];
  for (const report of reports) {
    const held = pins.find(({ x, y }) => Math.abs(x - report.x) < PIN[0] && Math.abs(y - report.y) < PIN[1]);
    if (held) held.ranks.push(report.rank); else pins.push({ ...report, ranks: [report.rank] });
  }
  return pins;
}

// reports: { id, rank, words, x, y } in CSS px, all outside the screen, newest
// first; panels: [left, top, right, bottom]; measure(text): the label's width.
export function edgeMarkers(reports, width, height, panels, measure) {
  const markers = [];
  for (const report of reports) {
    const marker = { members: [report] };
    stand(marker, width, height, panels, measure);
    // A joined marker is wider, so it may now meet another one: each time there
    // is one marker less, so this ends.
    for (let current = marker, other; ; stand(current = other, width, height, panels, measure)) {
      other = markers.find(held => held !== current && overlap(held.box, current.box));
      if (!other) { if (!markers.includes(current)) markers.push(current); break; }
      other.members = [...other.members, ...current.members].sort((a, b) => a.rank - b.rank);
      if (markers.includes(current)) markers.splice(markers.indexOf(current), 1);
    }
  }
  return markers;
}
