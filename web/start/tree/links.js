const svgNS = 'http://www.w3.org/2000/svg';

function route(from, to, origin) {
  const source = from.rect;
  const target = to.rect;
  if (target.left - source.right >= 10) {
    const x1 = source.right - origin.left;
    const y1 = source.top + source.height / 2 - origin.top;
    const x2 = target.left - origin.left;
    const y2 = target.top + target.height / 2 - origin.top;
    const turn = from.cell === to.cell ? (x1 + x2) / 2
      : Math.max(x1 + 3, Math.min(x2 - 3, from.gutter - origin.left));
    return `M${x1} ${y1} H${turn} V${y2} H${x2}`;
  }
  const x1 = source.left + source.width / 2 - origin.left;
  const x2 = target.left + target.width / 2 - origin.left;
  const goingDown = source.top < target.top;
  const y1 = (goingDown ? source.bottom : source.top) - origin.top;
  const y2 = (goingDown ? target.top : target.bottom) - origin.top;
  const turn = y1 + (goingDown ? 5 : -5);
  return `M${x1} ${y1} V${turn} H${x2} V${y2}`;
}

export function connectTree(frame, tiles, links) {
  const svg = document.createElementNS(svgNS, 'svg');
  svg.classList.add('technology-links');
  svg.setAttribute('aria-hidden', 'true');
  const paths = links.map(({ parent, child }) => {
    const path = document.createElementNS(svgNS, 'path');
    path.dataset.from = String(parent.key);
    path.dataset.to = String(child.key);
    if (!parent.available || !child.available) path.dataset.unavailable = '';
    svg.append(path);
    return { path, parent, child };
  });
  frame.prepend(svg);
  const redraw = () => {
    const origin = frame.getBoundingClientRect();
    const columns = new Map();
    const geometry = new Map();
    for (const [key, tile] of tiles) {
      const cell = tile.parentElement;
      if (!columns.has(cell)) columns.set(cell, cell.getBoundingClientRect().right - 3);
      geometry.set(key, { rect: tile.getBoundingClientRect(), cell, gutter: columns.get(cell) });
    }
    for (const { path, parent, child } of paths) {
      path.setAttribute('d', route(geometry.get(parent.key), geometry.get(child.key), origin));
    }
  };
  redraw();
  const resize = new ResizeObserver(redraw);
  resize.observe(frame);
  for (const tile of tiles.values()) resize.observe(tile);
  return () => resize.disconnect();
}
