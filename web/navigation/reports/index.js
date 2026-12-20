// Reports for the far view (#2017): the attacks, losses and sightings the client
// already knows, as numbered pins, an edge marker and a feed with Go. `go` moves
// the camera to a world place at the zoom it has.
import { createReports } from '/navigation/reports/model.js';
import { initReportsView } from '/navigation/reports/view.js';

export function initReports(go) {
  const model = createReports();
  const view = initReportsView(model, go);
  const add = (...args) => {
    if (model.add(...args)) view.changed();
  };
  return {
    // World x and y of each hit of a tick: a fight, when no manager names it.
    hits(places) {
      const now = performance.now();
      for (let at = 0; at + 1 < places.length; at += 2) {
        add('attacked', places[at], places[at + 1], 'Your units attacked', now, { generic: true });
      }
    },
    // `kind`: attacked, killed or lost, with the words the client has for it and
    // the age in ms of the alert.
    report: (kind, x, y, label, age = 0) => add(kind, x, y, label, performance.now() - age),
    // Foreign units that came into sight: an army, or a fleet.
    sighted: (x, y, fleet, count) =>
      add('sighted', x, y, fleet ? 'Enemy fleet sighted' : 'Enemy army sighted', performance.now(), { count }),
    show: view.show,
    draw: view.draw,
    reset() { model.clear(); view.reset(); },
  };
}
