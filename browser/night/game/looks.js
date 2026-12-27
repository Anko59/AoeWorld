/* global atob, Blob, createImageBitmap, document, Event, OffscreenCanvas */
// What the film of the night hides of the game's page, and where it puts the table of the realms.

/// Nothing but the land: the pictures of the way down.
export const HIDE =
  "#playground > :not(canvas), body > :not(#playground) { visibility: hidden !important }";
/// The moment stands still while the map is taken; the film goes on, so nothing says "paused". Nor
/// does it say that the runner has no graphics card, or that a picture took it long.
export const NO_NOTICE =
  "#game-paused, #drawing-notice, #game-frame-timeout { visibility: hidden !important }";
/// On the map the table of the realms keeps its five first and its first columns, without its controls, above
/// the land on the left, clear of the sentence; on the ground it would cover the fight.
export const SMALL_TABLE = `
  #spectator { top: 88px !important; bottom: auto !important; left: 80px !important; width: auto !important; zoom: 0.8 }
  #spectator tbody tr:nth-child(n + 6), #spectator tr > :nth-child(n + 5) { display: none !important }`;
/// The bar at the top shows the stores, the people and the age of `realm`, as the table's "Follow" asks for
/// them; the land stays in view for all realms. Runs in the page.
export const FOLLOW = (realm) => {
  const table = document.querySelector("#spectator");
  table.setAttribute("data-player", realm);
  table.dispatchEvent(new Event("watch"));
};
export const NO_TABLE = "#spectator { visibility: hidden !important }";
export const NO_CLOCK =
  '#game-clock, #spectator [data-part="time"] { visibility: hidden !important }';
/// The middle of the picture `text` (base64) in small, as pixels. Runs in the page.
export const SHRINK = async (text) => {
  const bytes = Uint8Array.from(atob(text), (one) => one.charCodeAt(0));
  const image = await createImageBitmap(new Blob([bytes]));
  const pen = new OffscreenCanvas(240, 180).getContext("2d");
  const [w, h] = [image.width, image.height];
  pen.drawImage(image, w / 4, h / 6, w / 2, (h * 2) / 3, 0, 0, 240, 180);
  return [...pen.getImageData(0, 0, 240, 180).data];
};
/// Whether the page shows all of its view, or has stopped. Runs in the page.
export const READY = () => {
  const seen = document.querySelector("#scene")?.dataset;
  if (document.querySelector("#game-error")?.dataset.clientStop)
    return "stopped";
  return (
    seen?.connected === "true" &&
    seen.viewPainted === "true" &&
    !Number(seen.chunksPending)
  );
};
