// What the film of the night hides of the game's page, and where it puts the table of the realms.

/// Nothing but the land: the pictures of the way down.
export const HIDE =
  "#playground > :not(canvas), body > :not(#playground) { visibility: hidden !important }";
/// The moment stands still while the map is taken; the film goes on, so nothing says "paused". Nor
/// does it say that the runner has no graphics card.
export const NO_NOTICE =
  "#game-paused, #drawing-notice { visibility: hidden !important }";
/// On the map the table of the realms keeps its five first, without its controls, in the corner below the
/// land; on the ground it would cover the middle of the picture, where the fight is.
export const SMALL_TABLE = `
  #spectator { top: auto !important; bottom: 8px; left: 8px !important; width: auto !important; zoom: 0.8 }
  #spectator tbody tr:nth-child(n + 6) { display: none !important }`;
export const NO_TABLE = "#spectator { visibility: hidden !important }";
export const NO_CLOCK =
  '#game-clock, #spectator [data-part="time"] { visibility: hidden !important }';
