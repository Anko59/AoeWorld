// Where the camera stands for the three pictures of a scene.
export const NAMES = ["start", "way", "decision"];
export const VIEW = { width: 1280, height: 720 };
export const SIZE = { width: 960, height: 540 };
/// 105 of them stay below 15 MB.
export const MOST_BYTES = 138_000;
/// Farther away the client draws signs instead of soldiers.
const FARTHEST = 0.1;
const NEAR = { way: 0.5, decision: 0.8 };

/// A tile is 128 wide and 64 high, and the land stands on its corner.
export function view(name, { x, y, size: [w, h] }) {
  if (name !== "start") return { x, y, zoom: NEAR[name] };
  const whole = Math.min(
    VIEW.width / ((w + h) * 64),
    VIEW.height / ((w + h) * 32),
  );
  // Where the land is larger than the picture, `x` and `y` are the middle of all
  // that matters on it: both sides, the towns and the goals.
  return whole < FARTHEST
    ? { x, y, zoom: FARTHEST }
    : { x: w / 2, y: h / 2, zoom: whole };
}
