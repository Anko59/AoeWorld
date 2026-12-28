// Deal land picked on the map: what a click means, the bar shown while
// picking and the marks over the picked towns. Near and far views alike: the
// client says where a click landed and where a tile is on screen.
import { provinceAt } from '/navigation/landscape/provinces/names.js';

// The town under the click, else the province: a whole one when its Governor
// can be named, otherwise that realm's towns in it.
function landAt(realms, point, reach, mapSide) {
  const far = seat => Math.hypot(seat.tile.x - point.x, seat.tile.y - point.y);
  const near = realms.flatMap(realm => realm.seats.map(seat => ({ realm, seat, away: far(seat) })))
    .filter(found => found.away <= reach).sort((a, b) => a.away - b.away)[0];
  if (near) return { side: near.realm.side, seat: near.seat };
  const province = provinceAt(point.x, point.y, mapSide);
  if (!province) return null;
  const inside = realms.map(realm => ({
    side: realm.side,
    towns: realm.seats.filter(seat => provinceAt(seat.tile.x, seat.tile.y, mapSide) === province),
  })).filter(realm => realm.towns.length);
  for (const { side, towns } of inside) {
    const governed = towns.find(seat => seat.governor != null);
    if (governed) return { side, province: governed.governor };
  }
  // With towns of both realms here the click does not say whose are meant.
  return inside.length === 1 ? inside[0] : null;
}

export function initPicking(panel, give, want) {
  const bar = document.createElement('div');
  bar.id = 'deal-picking';
  bar.hidden = true;
  const words = document.createElement('span');
  words.setAttribute('role', 'status');
  const done = document.createElement('button');
  done.type = 'button';
  done.textContent = 'Back to the deal';
  bar.append(words, done);
  const marks = document.createElement('div');
  marks.id = 'deal-marks';
  marks.setAttribute('aria-hidden', 'true');
  document.body.append(marks, bar);

  const picking = () => !bar.hidden && !panel.open;
  const count = () => {
    // With nothing picked the client sends no places: clear the old marks here.
    if (!give.towns().length && !want.towns().length) marks.replaceChildren();
    const towns = n => `${n} town${n === 1 ? '' : 's'}`;
    words.textContent = `Click a town or a province. You give ${towns(give.towns().length)}, you get ${towns(want.towns().length)}.`;
  };
  const stop = () => {
    bar.hidden = true;
    marks.replaceChildren();
  };
  done.addEventListener('click', () => {
    stop();
    document.getElementById('diplomacy-toggle').click();
  });

  return {
    start() {
      bar.hidden = false;
      panel.close();
      count();
    },
    // True when the click was for the deal, so it selects nothing else.
    pick(x, y, reach, mapSide) {
      if (panel.open) stop();
      if (!picking()) return false;
      const realms = [{ side: want, seats: want.seats ?? [] }, { side: give, seats: give.seats ?? [] }];
      const hit = landAt(realms, { x, y }, reach, mapSide);
      if (hit) hit.side.toggle(hit);
      count();
      return true;
    },
    // Flat tiles of the picked towns; the client answers with place().
    marks() {
      if (panel.open) stop();
      if (!picking()) return new Float64Array(0);
      return new Float64Array([give, want].flatMap(side => side.towns().flatMap(seat => [seat.tile.x, seat.tile.y])));
    },
    // Fractions of the map canvas, in the order marks() listed the towns.
    place(points) {
      const rect = document.getElementById('scene').getBoundingClientRect();
      const given = give.towns().length;
      while (marks.children.length > points.length / 2) marks.lastChild.remove();
      while (marks.children.length < points.length / 2) marks.append(document.createElement('span'));
      [...marks.children].forEach((mark, i) => {
        const x = rect.left + points[i * 2] * rect.width, y = rect.top + points[i * 2 + 1] * rect.height;
        mark.dataset.side = i < given ? 'give' : 'want';
        mark.textContent = i < given ? 'give' : 'get';
        mark.style.transform = `translate(${x}px, ${y}px) translate(-50%, -100%)`;
      });
    },
  };
}
