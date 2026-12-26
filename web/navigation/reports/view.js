// The far view's reports on screen: numbered pins at the places, an edge marker
// for each that is off the screen and the feed at the top right. Plain DOM that
// changes only when a report does, a camera frame moves or a second passes.
import { PANELS } from '/navigation/landscape/space.js';
import { KINDS, PINS, age } from '/navigation/reports/model.js';
import { edgeMarkers, joinPins } from '/navigation/reports/edges.js';
import { mark, pin } from '/navigation/reports/icons.js';

const FEED_ROWS = 5, EDGE_LABEL = { attacked: 'Under attack' };
// What an edge marker keeps clear of, measured at most this often.
const CLEAR_OF = `#top-bar, #age, #side-rail > *, ${PANELS}`, PANELS_MS = 250;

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

  let panels = [], measured = -Infinity;
  function clearOf(now) {
    if (now - measured < PANELS_MS) return panels;
    measured = now;
    return panels = Array.from(document.querySelectorAll(CLEAR_OF))
      .filter(node => node.checkVisibility({ visibilityProperty: true })).map(node => node.getBoundingClientRect())
      .filter(box => box.width && box.height).map(box => [box.left, box.top, box.right, box.bottom]);
  }
  // The width of a text on screen, with its padding and border.
  const pen = document.createElement('canvas').getContext('2d');
  function widthOf(size, around) {
    const widths = new Map();
    return text => {
      if (!widths.has(text)) {
        if (widths.size > 200) widths.clear();
        pen.font = `700 ${size}px 'Linux Libertine', Georgia, serif`;
        widths.set(text, Math.ceil(pen.measureText(text).width) + around);
      }
      return widths.get(text);
    };
  }
  const labelWidth = widthOf(11, 14), badgeWidth = widthOf(10, 6);

  // Pins and edge markers: only those of the newest PINS reports exist.
  function layout(now) {
    const reports = model.all(now).slice(0, PINS);
    const keep = new Set();
    const inside = [], outside = [], [width, height, scale] = shape;
    reports.forEach((report, index) => {
      keep.add(report.id);
      let holder = pins.get(report.id);
      if (!holder) {
        holder = { pin: pinNode(report), edge: edgeNode(report) };
        pins.set(report.id, holder);
        layer.append(holder.pin, holder.edge);
      }
      const rank = index + 1;
      const opacity = String(model.alpha(report, now));
      if (holder.pin.style.opacity !== opacity) holder.pin.style.opacity = holder.edge.style.opacity = opacity;
      if (!project) return;
      const [px, py] = project([report.x, report.y]);
      const x = px * scale, y = py * scale;
      holder.pin.hidden = holder.edge.hidden = true;
      if (x >= 0 && x < width && y >= 0 && y < height) inside.push({ id: report.id, rank, x, y });
      else outside.push({ id: report.id, rank, words: EDGE_LABEL[report.kind] ?? KINDS[report.kind].short, x, y });
    });
    for (const { members, x, y, text } of joinPins(inside, badgeWidth)) {
      const { pin: node } = pins.get(members[0].id), number = node.querySelector('.pin-number');
      node.hidden = false;
      if (number.textContent !== text) number.textContent = text;
      place(node, x, y);
    }
    // The newest report of a marker lends it its colour.
    for (const marker of outside.length ? edgeMarkers(outside, width, height, clearOf(now), labelWidth) : []) {
      const { edge } = pins.get(marker.members[0].id), words = edge.querySelector('span');
      edge.hidden = false;
      if (words.textContent !== marker.text) words.textContent = marker.text;
      place(edge, marker.x, marker.y);
      edge.querySelector('i').style.transform = `rotate(${marker.angle.toFixed(3)}rad)`;
      edge.classList.toggle('left', marker.left);
    }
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
