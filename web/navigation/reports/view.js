// The far view's reports on screen: numbered pins at the places, an edge marker
// for each that is off the screen and the feed at the top right. Plain DOM that
// changes only when a report does, a camera frame moves or a second passes.
import { KINDS, PINS, age } from '/navigation/reports/model.js';
import { mark, pin } from '/navigation/reports/icons.js';

const FEED_ROWS = 5, MARGIN = 26, EDGE_LABEL = { attacked: 'Under attack' };

export function initReportsView(model, go) {
  const layer = document.createElement('div');
  layer.id = 'report-pins';
  layer.hidden = true;
  layer.setAttribute('aria-hidden', 'true');
  const feed = document.createElement('section');
  feed.id = 'reports-feed';
  feed.className = 'far-stone';
  feed.setAttribute('aria-labelledby', 'reports-title');
  feed.innerHTML = '<h2 id="reports-title">Reports</h2><ol></ol>';
  feed.hidden = true;
  const rows = feed.querySelector('ol');
  document.body.append(layer);
  (document.getElementById('side-rail') ?? document.body).append(feed);

  let visible = false, timer = 0, project = null, shape = [1, 1, 1];
  let pulsed = 0, signature = '';
  const pins = new Map();   // report id -> element

  const colour = kind => KINDS[kind].colour;
  function title(report, rank) {
    const extra = report.kind === 'sighted' && report.count > 1 ? ` · ${report.count}` : '';
    return `${rank}. ${report.label}${extra}`;
  }
  function place(node, x, y) {
    const key = `${Math.round(x * 2)},${Math.round(y * 2)}`;
    if (node.dataset.at !== key) {
      node.dataset.at = key;
      node.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)`;
    }
  }
  function pinNode(report) {
    const node = document.createElement('div');
    node.className = 'report-pin';
    node.hidden = true;
    node.style.setProperty('--c', colour(report.kind));
    node.innerHTML = `<span class="pin-ring"></span><span class="pin-ring"></span><span class="pin-ring"></span>${pin(report.kind, colour(report.kind))}`;
    node.addEventListener('animationend', event => {
      if (event.target.classList.contains('pin-ring')) node.classList.remove('pulse');
    });
    return node;
  }
  function edgeNode(report) {
    const node = document.createElement('div');
    node.className = 'report-edge';
    node.hidden = true;
    node.style.setProperty('--c', colour(report.kind));
    node.innerHTML = '<i></i><span></span>';
    return node;
  }

  // A marker on a border the right-hand panels cover stands left of them.
  function clear(x, y, panels) {
    for (const panel of panels) {
      if (y > panel.top - 12 && y < panel.bottom + 12 && x > panel.left - 16) x = panel.left - 16;
    }
    return x;
  }

  // Pins and edge markers: only those of the newest PINS reports exist.
  function layout(now) {
    const reports = model.all(now).slice(0, PINS);
    const keep = new Set();
    const panels = Array.from(document.querySelectorAll('#side-rail > *'), node => node.getBoundingClientRect())
      .filter(box => box.width && box.height);
    reports.forEach((report, index) => {
      keep.add(report.id);
      let holder = pins.get(report.id);
      if (!holder) {
        holder = { pin: pinNode(report), edge: edgeNode(report) };
        pins.set(report.id, holder);
        layer.append(holder.pin, holder.edge);
      }
      const rank = index + 1;
      const number = holder.pin.querySelector('.pin-number');
      if (number.textContent !== String(rank)) number.textContent = String(rank);
      const opacity = String(model.alpha(report, now));
      if (holder.pin.style.opacity !== opacity) holder.pin.style.opacity = holder.edge.style.opacity = opacity;
      holder.edge.querySelector('span').textContent = `${rank}. ${EDGE_LABEL[report.kind] ?? KINDS[report.kind].short}`;
      if (!project) return;
      const [width, height, scale] = shape;
      const [px, py] = project([report.x, report.y]);
      const x = px * scale, y = py * scale;
      const inside = x >= 0 && x < width && y >= 0 && y < height;
      holder.pin.hidden = !inside;
      holder.edge.hidden = inside;
      if (inside) return place(holder.pin, x, y);
      // On the border, on the line from the middle of the screen to the report.
      const dx = x - width / 2, dy = y - height / 2;
      const reach = Math.min((width / 2 - MARGIN) / Math.abs(dx || 1e-6), (height / 2 - MARGIN) / Math.abs(dy || 1e-6));
      const at = width / 2 + dx * reach, down = height / 2 + dy * reach;
      const free = clear(at, down, panels);
      place(holder.edge, free, down);
      holder.edge.querySelector('i').style.transform = `rotate(${Math.atan2(dy, dx).toFixed(3)}rad)`;
      holder.edge.classList.toggle('left', dx > 0 || free < at);
    });
    for (const [id, holder] of pins) {
      if (keep.has(id)) continue;
      holder.pin.remove(); holder.edge.remove(); pins.delete(id);
    }
    const newest = reports[0];
    if (newest && newest.id !== pulsed) {
      pulsed = newest.id;
      const holder = pins.get(newest.id);
      holder.pin.classList.remove('pulse');
      void holder.pin.offsetWidth;
      holder.pin.classList.add('pulse');
    }
  }

  function renderFeed(now) {
    const reports = model.all(now);
    const next = reports.map((report, index) => `${report.id}:${index}:${report.label}:${report.count}`).join('|');
    if (next !== signature) {
      signature = next;
      rows.replaceChildren(...reports.map((report, index) => {
        const row = document.createElement('li');
        row.dataset.kind = report.kind;
        row.dataset.report = String(report.id);
        row.style.setProperty('--c', colour(report.kind));
        row.innerHTML = `<span class="report-icon">${mark(report.kind, 16)}</span><span class="report-text"><b></b><small></small></span><button type="button" class="report-go">Go ⏎</button>`;
        row.querySelector('b').textContent = title(report, index + 1);
        row.addEventListener('click', () => go(report.x, report.y));
        return row;
      }));
      rows.style.maxHeight = `${FEED_ROWS * 40}px`;
    }
    reports.forEach((report, index) => {
      const row = rows.children[index];
      const text = age(now - report.at) + ' ago';
      const small = row.querySelector('small');
      if (small.textContent !== text) small.textContent = text;
      const opacity = String(model.alpha(report, now));
      if (row.style.opacity !== opacity) row.style.opacity = opacity;
    });
    feed.hidden = !visible || !reports.length;
  }

  function tick() {
    const now = performance.now();
    renderFeed(now);
    layout(now);
    if (!model.all(now).length && timer) { clearInterval(timer); timer = 0; }
  }
  function refresh() {
    if (!visible) return;
    tick();
    if (!timer && model.all(performance.now()).length) timer = setInterval(tick, 1000);
  }
  return {
    // The far view is on or off.
    show(value) {
      if (visible === value) return;
      visible = value;
      layer.hidden = !value;
      if (!value) { feed.hidden = true; if (timer) { clearInterval(timer); timer = 0; } } else refresh();
    },
    // The far view painted a frame: `project` maps a world point to its canvas px.
    draw(projector, width, height, scale) {
      project = projector; shape = [width * scale, height * scale, scale];
      if (visible) layout(performance.now());
    },
    changed: refresh,
    reset() { project = null; signature = ''; pulsed = 0; for (const { pin: a, edge } of pins.values()) { a.remove(); edge.remove(); } pins.clear(); rows.replaceChildren(); feed.hidden = true; },
  };
}
