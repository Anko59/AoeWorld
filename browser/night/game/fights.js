// Which fight of a kept moment the film shows, as the tournament's films choose theirs: the largest by
// its smaller side, and rather one in the open than one behind trees.

/// The least men a side must have in the fight.
export const FEW = 5;
/// The seconds of film that one picture may stand for: a pause of the machine is cut out.
const STILL = 0.25;

/// The trees of `rows` (`GET /maps/<hash>/resources`) in squares of eight tiles.
export function forest(rows) {
  const trees = new Map();
  for (let i = 0; i + 1 < rows.length; i += 2) {
    if ((rows[i] & 7) !== 1) continue;
    const square = `${rows[i] >>> 13},${rows[i + 1] >>> 3}`;
    trees.set(square, (trees.get(square) ?? 0) + ((rows[i] >>> 3) & 127));
  }
  return trees;
}

/// How free of trees a place is, 0 to 1. Those a few tiles nearer to the camera stand before it.
export function open(trees, { x, y }) {
  const wood = (dx, dy) =>
    Math.min(1, (trees.get(`${(x + dx) >> 3},${(y + dy) >> 3}`) ?? 0) / 40);
  return 1 - (wood(0, 0) + wood(4, 4) + wood(5, 0) + wood(0, 5)) / 4;
}

/// The men of both `realms` in the fight, in their order.
export const men = (fight, realms) =>
  realms.map((realm) => fight.players[realm] ?? 0);

/// The best of `fights` between `realms` within `reach` tiles of `place`, with its worth; none when
/// one side is almost gone.
export function best(fights, realms, place, reach, trees) {
  return fights
    .filter(
      (one) =>
        Math.max(Math.abs(one.x - place.x), Math.abs(one.y - place.y)) <=
          reach && Math.min(...men(one, realms)) >= FEW,
    )
    .map((one) => ({
      ...one,
      worth: Math.min(...men(one, realms)) * (0.15 + 0.85 * open(trees, one)),
    }))
    .toSorted((a, b) => b.worth - a.worth)[0];
}

/// The men of both `realms` in the fights a picture of `w` by `h` pixels shows round one of `places`:
/// the middle of a battle can lie beside the picture of it.
export function inView(fights, realms, places, zoom, w, h) {
  const seen = fights.filter((one) =>
    places.some((at) => {
      const [dx, dy] = [one.x - at.x, one.y - at.y];
      return (
        Math.abs(dx - dy) < w / 128 / zoom && Math.abs(dx + dy) < h / 64 / zoom
      );
    }),
  );
  return realms.map((_, side) =>
    seen.reduce((sum, one) => sum + men(one, realms)[side], 0),
  );
}

/// Where the camera looks for the fighters, in tiles from the middle of a fight: the server tells only the
/// middle of all men in a square of 48 tiles, and between two crowds that is an empty field.
export const AROUND = [
  [0, 0],
  [14, 0],
  [-14, 0],
  [0, 14],
  [0, -14],
  [14, 14],
  [-14, -14],
  [14, -14],
  [-14, 14],
];
/// The part of a picture that moves in a good view of a fight, and in the least one worth a scene.
export const LIVELY = 0.08;
export const STILLEST = 0.03;

/// The part of the pixels that differ between two pictures of one place.
export function moved(before, after) {
  let count = 0;
  for (let i = 0; i < before.length; i += 4) {
    const light = (of) => of[i] + of[i + 1] + of[i + 2];
    if (Math.abs(light(before) - light(after)) > 72) count++;
  }
  return count / (before.length / 4);
}

/// The times of the pictures of the ground in the film, from the seconds they were taken at.
export function steady(taken, slow) {
  let at = 0;
  return taken.map((now, n) => {
    if (n) at += Math.min(STILL, (now - taken[n - 1]) * slow);
    return at;
  });
}

/// The seconds of a clock of the page, as 7:05 or 1:07:05.
export const seconds = (text) =>
  text.split(":").reduce((sum, part) => sum * 60 + Number(part), 0);
