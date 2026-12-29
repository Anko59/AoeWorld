/* global atob, Blob, createImageBitmap, document, getComputedStyle, OffscreenCanvas */
// Keep both game canvases. A warning must remain visible and veto the shot.
export const HIDE = `
  #playground > :not(#scene, #strategic-scene, #game-error, #game-frame-timeout),
  body > :not(#playground, #game-error, #game-frame-timeout) { visibility: hidden !important }
`;
/// The middle of the picture `text` (base64) in small, as pixels. Runs in the page.
export const SHRINK = async (text) => {
  const bytes = Uint8Array.from(atob(text), (one) => one.charCodeAt(0));
  const image = await createImageBitmap(new Blob([bytes]));
  const pen = new OffscreenCanvas(240, 180).getContext("2d");
  const [w, h] = [image.width, image.height];
  pen.drawImage(image, w / 4, h / 6, w / 2, (h * 2) / 3, 0, 0, 240, 180);
  return [...pen.getImageData(0, 0, 240, 180).data];
};
// The first painted frame may still be a schematic map. Check the actual
// canvas after the terrain redraw, including its labels in the whole view.
export function ready(whole) {
  const seen = document.querySelector("#scene")?.dataset;
  const error = document.querySelector("#game-error");
  const timeout = document.querySelector("#game-frame-timeout");
  if (
    error?.dataset.clientStop ||
    (error && !error.hidden) ||
    (timeout && Number(getComputedStyle(timeout).opacity) > 0)
  )
    return "stopped";
  if (
    seen?.connected !== "true" ||
    seen.viewPainted !== "true" ||
    Number(seen.chunksPending) ||
    Number(seen.chunksFailed)
  )
    return false;
  if (seen.lod === "sprites") return !whole;
  const map = document.querySelector("#strategic-scene");
  if (!map || map.hidden) return false;
  const data = map.dataset;
  return (
    data.relief === "source-shaded" &&
    data.terrainDraws === "1" &&
    (!whole || (Number(data.realmNames) > 0 && Number(data.holdingRuns) > 0))
  );
}
