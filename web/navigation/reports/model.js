// The reports of the far view: what happened to the player's realm and where.
// Pure data, no DOM: the order, the merging of one fight into one report, the
// limits and the fading are all decided here.
export const KINDS = {
  captured: { colour: '#167e82', short: 'Seat captured', merge: 0, within: 0 },
  conquered: { colour: '#b67e10', short: 'Kingdom taken', merge: 0, within: 0 },
  attacked: { colour: '#d8261c', short: 'Attacked', merge: 24, within: 30_000 },
  killed: { colour: '#8c1414', short: 'Killed', merge: 0, within: 0 },
  lost: { colour: '#e07a1c', short: 'Town lost', merge: 0, within: 0 },
  sighted: { colour: '#e2b84a', short: 'Sighted', merge: 40, within: 60_000 },
};
export const PINS = 6;          // on the map at once, the newest
export const FADE_MS = 180_000; // a pin this old fades
export const FADE_SPAN_MS = 60_000;
export const KEEP = 20;         // in the feed, scrolled
export const FORGET_MS = 900_000;

export function createReports() {
  let list = [], nextId = 1, revision = 0;
  return {
    revision: () => revision,
    // Newest first. A report merges into the fight (or sighting) it belongs to;
    // `generic` ones, which name nobody, never replace a named label.
    add(kind, x, y, label, now, { generic = false, count = 1 } = {}) {
      const rule = KINDS[kind];
      if (!rule || ![x, y, now].every(Number.isFinite)) return null;
      let report = rule.merge && list.find(known => known.kind === kind
        && now - known.at <= rule.within && Math.hypot(known.x - x, known.y - y) <= rule.merge);
      if (report) {
        report.at = now; report.x = x; report.y = y;
        if (!generic || report.generic) { report.label = label; report.generic = generic; }
        report.count = kind === 'sighted' ? report.count + count : 1;
        report.fresh = false;
      } else {
        report = { id: nextId++, kind, x, y, label, at: now, count, generic, fresh: true };
        list.push(report);
      }
      list.sort((a, b) => b.at - a.at || b.id - a.id);
      if (list.length > KEEP) list.length = KEEP;
      revision++;
      return report;
    },
    // The retained list, newest first. Forgets what is far too old.
    all(now) {
      if (list.length && now - list[list.length - 1].at > FORGET_MS) {
        list = list.filter(report => now - report.at <= FORGET_MS);
        revision++;
      }
      return list;
    },
    // 1 until the fade starts, then down to 0.3 over a minute.
    alpha: (report, now) => Math.max(0.3, Math.min(1, 1 - (now - report.at - FADE_MS) / FADE_SPAN_MS)),
    clear() { list = []; revision++; },
  };
}

// "0:12" for the age of a report.
export function age(ms) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}
