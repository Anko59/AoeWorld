const styles = { Fleet: '#83c7df', Dock: '#83c7df' };

export function initIntelligence(changed) {
  const panel = document.createElement('section');
  panel.id = 'civic-intelligence-map';
  panel.className = 'far-stone';
  panel.setAttribute('aria-labelledby', 'civic-intelligence-title');
  panel.innerHTML = '<h2 id="civic-intelligence-title">Intelligence sightings</h2><ul></ul>';
  panel.hidden = true;
  (document.getElementById('side-rail') ?? document.body).append(panel);
  const list = panel.querySelector('ul');
  let contacts = [], tick = 0, hz = 20, next = 0, pending, rendered = '';

  function hide() { panel.hidden = true; }
  function reset() {
    pending?.abort();
    pending = undefined;
    contacts = [];
    next = 0;
    hide();
  }

  async function poll([worldWidth, worldHeight, cx, cy, width, height, zoom]) {
    const now = performance.now();
    if (pending || now < next || !(zoom > 0) || !worldWidth || !worldHeight) return;
    const token = localStorage.getItem('aoeworld.resume-token');
    if (!token) return;
    const x = Math.max(0, Math.min(worldWidth - 1, Math.floor(cx)));
    const y = Math.max(0, Math.min(worldHeight - 1, Math.floor(cy)));
    const radius = Math.max(1, Math.min(Math.max(worldWidth, worldHeight),
      Math.ceil(width / (256 * zoom) + height / (128 * zoom))));
    const query = new URLSearchParams({ x, y, radius });
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 5000);
    pending = controller;
    next = now + 5000;
    try {
      const response = await fetch('/match/intelligence?' + query, {
        headers: { 'X-AoeWorld-Controller-Token': token }, cache: 'no-store', signal: controller.signal,
      });
      if (!response.ok) return;
      const report = await response.json();
      if (pending !== controller || !Array.isArray(report.contacts) || !(report.hz > 0)) return;
      const incoming = report.contacts.filter(row => Object.hasOwn(styles, row.kind)
        && Number.isFinite(row.at?.x) && Number.isFinite(row.at?.y)
        && Number.isFinite(row.size) && Number.isFinite(row.seen));
      const changedSightings = incoming.length || contacts.length;
      contacts = incoming;
      tick = report.tick;
      hz = report.hz;
      if (changedSightings) changed();
    } catch (error) {
      if (error.name !== 'AbortError') console.warn('Intelligence sightings could not load', error);
    } finally {
      clearTimeout(timeout);
      if (pending === controller) pending = undefined;
    }
  }

  function draw(context, project, width, height, scale, space) {
    const rows = [];
    context.save();
    const size = 10 / scale;
    context.lineWidth = 2 / scale;
    for (const { kind, at, size: count, seen } of contacts) {
      let [x, y] = project([at.x + 0.5, at.y + 0.5]);
      if (x < 0 || y < 0 || x >= width || y >= height) continue;
      if (space) {
        const point = space.place(x * scale, y * scale, 6, 6, 6, -7, 'sighting') ?? [x * scale, y * scale];
        x = point[0] / scale; y = point[1] / scale;
      }
      context.fillStyle = '#281d15';
      context.strokeStyle = styles[kind];
      context.beginPath();
      const building = kind === 'Dock';
      if (building) context.rect(x - size / 2, y - size / 2, size, size);
      else context.arc(x, y, size / 2, 0, Math.PI * 2);
      context.fill();
      context.stroke();
      const age = Math.max(0, Math.floor((tick - seen) / hz));
      if (rows.length < 4) rows.push(`${kind}${building ? '' : ` · ${count}`} · seen ${age}s ago`);
    }
    context.restore();
    panel.hidden = !rows.length;
    const signature = rows.join('\n');
    if (signature !== rendered) {
      rendered = signature;
      list.replaceChildren(...rows.map(text => Object.assign(document.createElement('li'), { textContent: text })));
    }
  }

  return { hide, reset, poll, draw };
}
