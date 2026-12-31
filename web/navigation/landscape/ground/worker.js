// The raster belongs to this map. The page starts a new worker when it changes.
import { squarePixels } from '/navigation/landscape/ground/paint.js';

let land;
self.onmessage = ({ data: { raster, square, counts } }) => {
  if (raster) land = raster;
  const pixels = squarePixels(square, land, counts);
  self.postMessage(pixels, [pixels.buffer]);
};
