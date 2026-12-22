// What the diplomacy scoreboard says of every seat: its alliance network and
// its strength. Rows of eight numbers: player, team, stance toward you,
// surrendered, then military, economy, technology and society points.
export function readStanding(values) {
  const seats = new Map();
  for (let at = 0; at + 7 < values.length; at += 8) {
    const [owner, team, , surrendered, ...points] = values.slice(at, at + 8);
    seats.set(owner, { team, surrendered: !!surrendered, strength: points.reduce((a, b) => a + b, 0) });
  }
  return seats;
}

// The strongest seats carry a star on the map.
export const STARRED = 3;

export function initStanding(changed) {
  let seats = new Map(), last = '', revision = 0;
  window.addEventListener('aoe-scores', event => {
    const key = event.detail.join();
    if (key === last) return;
    last = key; seats = readStanding(event.detail); revision++; changed();
  });
  return {
    get revision() { return revision; },
    // Members of one alliance network never fight each other.
    teamOf: owner => seats.get(owner)?.team ?? owner,
    strength: owner => seats.get(owner)?.strength ?? 0,
    // Strength as a share of the strongest seat, and whether it is one of the
    // STARRED strongest. Without scores every realm weighs the same.
    weigh(owner) {
      let most = 0, above = 0;
      const own = seats.get(owner)?.strength ?? 0;
      for (const seat of seats.values()) {
        most = Math.max(most, seat.strength);
        if (seat.strength > own) above++;
      }
      return { share: most ? own / most : 0, star: !!most && above < STARRED };
    },
    reset() { seats = new Map(); last = ''; revision++; },
  };
}
