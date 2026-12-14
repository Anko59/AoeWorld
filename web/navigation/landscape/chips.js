// Small plaques count the buildings folded into each place. Armies are never
// folded in: each one is its own symbol.
export function drawChips(context, placed, scale) {
  const u = 1 / scale;
  context.font = `bold ${Math.round(11 * u)}px 'Linux Libertine', serif`;
  context.textBaseline = 'middle'; context.textAlign = 'left';
  for (const p of placed) {
    if (p.buildings <= 1) continue;
    const cell = 18 * u;
    const text = String(p.buildings);
    const total = cell + 2 * u + context.measureText(text).width + 8 * u;
    let x = p.x - total / 2;
    const y = p.top + p.h + 6 * u;
    context.beginPath(); context.roundRect(x, y - 10 * u, total, 20 * u, 8 * u);
    context.fillStyle = p.owned ? '#1b140ccc' : '#1b140c99'; context.fill();
    x += 4 * u;
    const cx = x + cell / 2;
    context.fillStyle = '#d8c594'; context.beginPath(); context.moveTo(cx - 5 * u, y); context.lineTo(cx, y - 5 * u); context.lineTo(cx + 5 * u, y); context.lineTo(cx + 4 * u, y + 5 * u); context.lineTo(cx - 4 * u, y + 5 * u); context.closePath(); context.fill();
    context.fillStyle = '#fff6d8'; context.fillText(text, x + cell + 2 * u, y + .5 * u);
  }
}
