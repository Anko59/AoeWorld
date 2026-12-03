import { bounds } from '/navigation/cockpit/history.js';

export const minZoomTicks = hz => 10 * hz;

export function dragToZoom(canvas, readRange, applyZoom) {
  const shade = canvas.nextElementSibling;
  let drag;
  const x = event => {
    const { left } = canvas.getBoundingClientRect();
    const right = canvas.clientWidth - bounds.right;
    return Math.max(bounds.left, Math.min(right, event.clientX - left - canvas.clientLeft));
  };
  const time = (position, range) => Math.round(range.from +
    (position - bounds.left) / Math.max(1, canvas.clientWidth - bounds.left - bounds.right) * (range.until - range.from));

  canvas.onpointerdown = event => {
    if (drag || !event.isPrimary || event.button !== 0) return;
    const range = readRange();
    if (range.until - range.from <= minZoomTicks(range.hz)) return;
    drag = { id: event.pointerId, start: x(event), range };
    canvas.setPointerCapture(event.pointerId);
  };
  canvas.onpointermove = event => {
    if (drag?.id !== event.pointerId) return;
    const end = x(event);
    shade.style.left = `${Math.min(drag.start, end) + canvas.clientLeft}px`;
    shade.style.width = `${Math.abs(drag.start - end)}px`;
    shade.hidden = false;
  };
  function clear(event) {
    if (drag?.id !== event.pointerId) return;
    drag = undefined;
    shade.hidden = true;
  }
  canvas.onpointercancel = clear;
  canvas.onlostpointercapture = clear;
  canvas.onpointerup = event => {
    if (drag?.id !== event.pointerId) return;
    const { start, range } = drag, end = x(event);
    clear(event);
    if (Math.abs(start - end) < 6) return;
    applyZoom(time(Math.min(start, end), range), time(Math.max(start, end), range));
  };
}
