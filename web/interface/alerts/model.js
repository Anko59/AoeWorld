// The owner's hierarchy alerts (#2025) as the chronicle and the herald slips show them.
// Pure data, no DOM: what is kept, what is seen and which slips are up.
export const KEEP = 200;
export const SLIPS = 3;
export const NEWS_MS = 10_000;  // older than this on arrival, it is history: no slip
export const STAY_MS = 20_000;  // a slip goes by itself after this, an urgent one a little later
export const URGENT_MS = 30_000;
export const HOLD_MS = 5_000;   // under the pointer it waits, and this long after

const TOPICS = {
  SeatCaptured: 'towns', KingKilled: 'council', KingdomTaken: 'towns',
  ManagerAttacked: 'army', ManagerKilled: 'army', TownLost: 'towns',
  ProvinceUngoverned: 'towns', OrderDone: 'system', OrderRefused: 'system',
  TraderWaits: 'towns',
  ManagerWaits: 'towns', ArmyHungry: 'army',
};
const SEATS = ['Chancellor', 'Marshal', 'HighAdmiral', 'Spymaster', 'HighChaplain', 'MasterOfCoin'];

export const topic = alert => (SEATS.includes(alert.role) ? 'council' : TOPICS[alert.kind] ?? 'system');

export function title(alert, roleName = alert.role ?? 'Army') {
  return {
    SeatCaptured: 'Seat captured', KingKilled: 'King killed', KingdomTaken: 'Kingdom taken',
    ManagerAttacked: `${roleName} attacked`, ManagerKilled: alert.role ? `${roleName} killed` : 'Manager killed',
    TownLost: 'Town Center lost', ProvinceUngoverned: 'Province ungoverned',
    OrderDone: 'Order done', OrderRefused: 'Order refused',
    TraderWaits: 'No trade partner',
    ManagerWaits: `${roleName} waits`,
    ArmyHungry: 'Soldiers hungry',
  }[alert.kind] ?? alert.kind;
}

export function createAlerts() {
  let list = [], world = null; // newest first
  return {
    // Reports belong to one world: another one, or a reset, starts with none. A reconnect to the
    // same world keeps them, with what has been seen.
    world(id) {
      if (id && id === world) return false;
      world = id || null;
      list = [];
      return true;
    },
    // `alert` as the server sends it, `age` in ms. A reconnect sends the log again: those are held.
    add(alert, age, now) {
      if (!alert || !(alert.id > 0) || !alert.place?.tile) return null;
      if (list.length && alert.id <= list[0].id) return null;
      const at = now - age;
      const entry = { ...alert, at, seen: false, slip: age <= NEWS_MS, until: at + (alert.urgency === 'Urgent' ? URGENT_MS : STAY_MS) };
      list.unshift(entry);
      if (list.length > KEEP) list.length = KEEP;
      return entry;
    },
    all: filter => (filter && filter !== 'all' ? list.filter(entry => topic(entry) === filter) : list),
    unseen: () => list.reduce((count, entry) => count + !entry.seen, 0),
    // Slips up now, newest first. None waits for a click: the chronicle keeps every report.
    slips: now => list.filter(entry => entry.slip && now < entry.until),
    hold(now) { for (const entry of this.slips(now)) entry.until = Math.max(entry.until, now + HOLD_MS); },
    see(entry) { entry.seen = true; entry.slip = false; },
    seeAll() { for (const entry of list) { entry.seen = true; entry.slip = false; } },
    clear() { list = []; },
  };
}

// "Just now", "45 s ago", "3 min ago".
export function age(ms) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  if (seconds < 5) return 'just now';
  return seconds < 60 ? `${seconds} s ago` : `${Math.floor(seconds / 60)} min ago`;
}
