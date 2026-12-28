import { initOverlay } from '/navigation/minimap/overlay.js';

// The minimap has its own projection. The large map uses the same camera
// coordinates as the troops, including the flat plane in the far view.
const crown = '<path d="M-7 2 -9-6 -4-3 0-9 4-3 9-6 7 2Z M-7 4H7" fill="#ffdd73" stroke="#351808" stroke-width="2.4" paint-order="stroke" stroke-linejoin="round"/>';
const ns = 'http://www.w3.org/2000/svg';

export function initKings(mini, map) {
  const overview = initOverlay(mini);
  const active = new Map();
  function add(id) {
    const symbol = document.createElementNS(ns, 'g');
    symbol.innerHTML = crown;
    const pin = document.createElementNS(ns, 'g');
    pin.innerHTML = '<path d="M0 0 -12-15 0-30 12-15Z" fill="#762d23" stroke="#ffe0a2" stroke-width="1.5"/>' +
      '<g transform="translate(0 -14) scale(.9)">' + crown + '</g><text y="-36" text-anchor="middle" fill="#ffe6aa" stroke="#21150b" stroke-width="3" paint-order="stroke" font-size="13" font-weight="bold"></text>';
    pin.dataset.king = symbol.dataset.king = id;
    map.append(pin);
    const marker = { symbol, pin };
    active.set(id, marker);
    return marker;
  }
  return {
    draw: overview.draw,
    update(rows) {
      if (!rows.length && !active.size) return;
      const keep = new Set();
      for (let i = 0; i < rows.length; i += 6) {
        const [id, x, y, opacity, left, top] = rows.subarray(i, i + 6);
        const marker = active.get(id) ?? add(id);
        keep.add(id);
        if (marker.x !== x || marker.y !== y) {
          overview.add(marker.symbol, [x, y]);
          Object.assign(marker, { x, y });
        }
        const { pin, symbol } = marker;
        pin.setAttribute('transform', `translate(${left} ${top})`);
        const realm = window.aoeDiplomacy?.name?.(id) ?? `Realm ${id + 1}`;
        const label = `${realm} · ${opacity === 100 ? 'King' : 'Last seen'}`;
        if (pin.lastChild.textContent !== label) pin.lastChild.textContent = label;
        pin.style.opacity = symbol.style.opacity = opacity / 100;
      }
      for (const [id, { symbol, pin }] of active) {
        if (keep.has(id)) continue;
        overview.remove(symbol);
        pin.remove();
        active.delete(id);
      }
    },
  };
}
