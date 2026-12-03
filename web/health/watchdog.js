import { reportStop } from './report.js';

let timer;
self.onmessage = ({ data }) => {
  clearTimeout(timer);
  if (!data) return;
  const { delay, token, renderer } = data;
  timer = setTimeout(() => {
    self.postMessage('frame-timeout');
    void reportStop({ reason: 'frame-timeout', token, renderer });
  }, delay);
};
