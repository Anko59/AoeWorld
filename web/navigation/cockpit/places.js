// Where armies gather, on the far view: a flag, and beside it how many men of
// the order are trained. Sizes are CSS px; `scale` is CSS px per canvas px.
const FLAG = '#ffd94a', EDGE = '#66390e';

function flag(context, x, y) {
  context.beginPath(); context.ellipse(x, y, 7, 3.5, 0, 0, Math.PI * 2);
  context.strokeStyle = EDGE; context.lineWidth = 3; context.stroke();
  context.strokeStyle = FLAG; context.lineWidth = 1.5; context.stroke();
  context.beginPath();
  context.moveTo(x, y); context.lineTo(x, y - 24); context.lineTo(x + 15, y - 19); context.lineTo(x, y - 14);
  context.closePath();
  context.fillStyle = FLAG; context.fill();
  context.strokeStyle = EDGE; context.lineWidth = 1.5; context.stroke();
}

function board(context, x, y, { trained, wanted, waits }) {
  const text = `${trained.toLocaleString('en-US')} / ${wanted.toLocaleString('en-US')}`;
  context.font = 'bold 12px sans-serif';
  const width = Math.max(56, Math.ceil(context.measureText(text).width) + 12);
  context.fillStyle = '#2d2012e6'; context.strokeStyle = waits ? '#e09a3c' : FLAG; context.lineWidth = 1;
  context.beginPath(); context.rect(x + .5, y + .5, width, 23); context.fill(); context.stroke();
  context.fillStyle = '#fff3cd'; context.textAlign = 'center'; context.textBaseline = 'alphabetic';
  context.fillText(text, x + width / 2, y + 13);
  context.fillStyle = '#0c1518'; context.fillRect(x + 4, y + 17, width - 7, 4);
  context.fillStyle = FLAG; context.fillRect(x + 4, y + 17, (width - 7) * Math.min(1, trained / Math.max(1, wanted)), 4);
}

export function drawPlaces(context, project, scale, chosen, orders) {
  const at = ([x, y]) => project([x, y]).map(value => value * scale);
  context.save();
  context.setTransform(1 / scale, 0, 0, 1 / scale, 0, 0);
  if (chosen) flag(context, ...at(chosen));
  for (const order of orders) {
    const [x, y] = at([order.x, order.y]);
    flag(context, x, y);
    board(context, x + 18, y - 28, order);
  }
  context.restore();
  return orders.length + (chosen ? 1 : 0);
}
