import { reportStop } from './report.js';

let timer;
self.onmessage = ({ data }) => {
  clearTimeout(timer);
  if (!data) return;
  const { delay, token, renderer, beat } = data;
  timer = setTimeout(() => {
    self.postMessage(beat);
    void reportStop({ reason: 'frame-timeout', token, renderer });
  }, delay);
};
