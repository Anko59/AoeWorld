/* global document */
// The film's canvas and what every part of a picture is drawn with.
export const WIDTH = 1280;
export const HEIGHT = 720;

export const GOLD = "#ffe2a0";
export const TEXT = "#fff0cd";
export const DIM = "#c8bca0";
export const PANEL = "rgba(16,13,9,.82)";
export const RIM = "rgba(150,118,62,.9)";
const canvas = document.querySelector("canvas");
/// The film being drawn: its notes, story and colours, filled by `start`.
export const film = {};
export const pen = canvas.getContext("2d");
export const css = (colour, alpha = 1) => `rgba(${colour.join(",")},${alpha})`;
/// A realm's colour, light enough to read on the dark panel.
export const light = (colour) =>
  colour.map((value) => Math.min(255, Math.round(70 + value * 0.75)));

export function panel(x, y, width, height) {
  pen.beginPath();
  pen.roundRect(x, y, width, height, 8);
  pen.fillStyle = PANEL;
  pen.fill();
  pen.lineWidth = 1.5;
  pen.strokeStyle = RIM;
  pen.stroke();
}

export function write(
  text,
  x,
  y,
  size,
  colour,
  { bold = false, align = "left", font = "Libertine" } = {},
) {
  pen.font = `${bold ? "bold " : ""}${size}px ${font}`;
  pen.textAlign = align;
  pen.textBaseline = "middle";
  pen.fillStyle = colour;
  pen.fillText(text, x, y);
}

/// A name on the map, readable on any ground.
export function label(text, x, y, size, colour) {
  pen.lineWidth = size / 5;
  pen.strokeStyle = "rgba(10,8,5,.85)";
  pen.font = `bold ${size}px Libertine`;
  pen.textAlign = "center";
  pen.textBaseline = "middle";
  pen.lineJoin = "round";
  pen.strokeText(text, x, y);
  write(text, x, y, size, colour, { bold: true, align: "center" });
}
