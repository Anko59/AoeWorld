import table from './titles.js';

// What a civilisation calls a manager role (#1977). titles.js is the one table, shared with the
// Rust build (crates/core/src/manager_titles.rs). An unknown civilisation or role keeps the
// generic English name, so nothing breaks while the civilisation roster has not loaded.
const civs = table.civs;
const index = new Map(table.roles.map((role, at) => [role, at]));

export function managerTitle(role, civ) {
  const at = index.get(role);
  if (at === undefined) return role;
  const entry = civs[civ];
  if (!entry) return table.generic[at];
  return entry[role] ?? table.groups[entry.group][at];
}

// The viewer's own civilisation: the roster `initPlayerCivilisations` publishes.
export const ownTitle = role => managerTitle(role, window.aoeCivilisations?.viewerName?.());
export const titleOfPlayer = (role, player) => managerTitle(role, window.aoeCivilisations?.nameOf?.(player));

// A civilisation's Captain and General share a fighting type. Their portraits follow in rank order.
const captainOf = civ => window.aoeCaptains?.get(civ);
export const ownCaptainLeads = () => captainOf(window.aoeCivilisations?.viewerName?.())?.[0] ?? '';
export const captainOfPlayer = player => captainOf(window.aoeCivilisations?.nameOf?.(player));
