import { declutter } from '/navigation/landscape/layout/declutter.js';

// Army reports give a world point but no actor-group id. Index the source
// positions as well as the centroid, so a merged host keeps its command plate.
function hostIndex(entries, project, scale) {
  const cells = new Map(), cell = x => Math.floor(x / 32);
  for (const entry of entries) {
    if (entry.eco) continue;
    const { ax, ay, r, group } = entry;
    for (const member of group.members ?? [group]) {
      const [x, y] = project(member.world);
      if (!(member.type & 2)) cells.set((cell(x * scale) * 65536 + cell(y * scale)) * 2 + Number(member.friendly), entry);
    }
    for (let x = cell(ax - r); x <= cell(ax + r); x++) {
      for (let y = cell(ay - r); y <= cell(ay + r); y++) {
        const key = (x * 65536 + y) * 2 + Number(group.friendly);
        if (!cells.has(key)) cells.set(key, entry);
      }
    }
  }
  return (x, y, owned) => cells.get((cell(x) * 65536 + cell(y)) * 2 + Number(!!owned));
}

export function planCards(armies, economy, options, project, scale, width, height, space, entries) {
  const positions = new Map(), dense = economy.length > 12, host = hostIndex(entries, project, scale);
  const loose = [];
  let grouped = 0;
  function collect(rows, army, w, h) {
    // Normalize the axes by card size. Stewards belong to the viewer.
    // Foreign reports lack a seat id and must not be summed by palette.
    const items = [];
    for (const row of rows) {
      const i = army ? 1 : 2;
      const [x, y] = project(row.slice(i, i + 2));
      if (x < -100 || y < -60 || x > width + 100 || y > height + 60) continue;
      items.push({ x: x * scale / w, y: y * scale / h, row, count: 1, lane: army && !row[3] ? row[0] + 1 : 0 });
    }
    function merge(a, b) {
      const total = a.count + b.count;
      a.x += (b.x - a.x) * b.count / total;
      a.y += (b.y - a.y) * b.count / total;
      a.count = total;
      if (b.row[4] > a.row[4]) a.row = b.row;
      grouped++;
    }
    const cards = declutter(items, () => .5, merge, true);
    for (const card of cards.sort((a, b) => b.row[4] - a.row[4])) {
      const ax = card.x * w, ay = card.y * h;
      const bubble = army && host(ax, ay, card.row[3]);
      if (bubble && !bubble.card) bubble.card = card;
      else if (bubble && card.row[3] && bubble.card.row[3]) merge(bubble.card, card);
      else {
        const place = () => {
          const point = space.place(ax, ay, w / 2 + 3, h / 2 + 3, h / 2 + 3, -3, 'card');
          if (point) record(army, card, ...point);
        };
        if (army) loose.push(place); else place();
      }
    }
  }
  function record(army, card, x, y) {
    positions.set((army ? 'a' : 'e') + card.row[0], { point: [x / scale, y / scale], reports: card.count });
  }
  if (options.armies) collect(armies, true, 84, 38);
  return {
    attach(entry) {
      if (entry.card) record(true, entry.card, entry.px + entry.half + 45, entry.py);
    },
    generals() { for (const place of loose) place(); },
    stewards() {
      if (options.economy) collect(economy, false, dense ? 52 : 118, dense ? 38 : 34);
      return { positions, dense, grouped };
    },
  };
}
