// The report marks, drawn once as SVG on a 16 px grid in white.
const MARKS = {
  captured: '<path d="M3 1h1.7v14H3zM5 2q2-1.6 4 0t5 0v7q-2.5 1.6-5 0T5 9z" fill="#fff"/>',
  conquered: '<path d="M1 4l4 3 3-5 3 5 4-3-2 7H3zM3 12h10v2H3z" fill="#fff"/>',
  attacked: '<path d="M3 2l6 6M13 2L7 8M2.5 13.5l3-3M13.5 13.5l-3-3M5 12l-2 2M11 12l2 2" stroke="#fff" stroke-width="1.8" stroke-linecap="round" fill="none"/>',
  killed: '<path d="M8 1.5c-3 0-5 2-5 4.6 0 1.6.8 2.8 1.8 3.5V12h6.4V9.6c1-.7 1.8-1.9 1.8-3.5C13 3.500 11 1.500 8 1.500z" fill="#fff"/><circle cx="5.800" cy="6.500" r="1.400" fill="#5a0a0a"/><circle cx="10.200" cy="6.500" r="1.400" fill="#5a0a0a"/><path d="M6.500 12v2.200M8 12v2.200M9.500 12v2.200" stroke="#fff" stroke-width="1.100"/>',
  lost: '<path d="M8 1c.5 2.400 3.800 3.800 3.800 7.200A3.800 3.800 0 0 1 8 12 3.800 3.800 0 0 1 4.200 8.200c0-1.400.7-2.200 1.300-3 .3 1 .8 1.500 1.400 1.600C6.700 5 7 2.800 8 1z" fill="#fff"/><path d="M8 14.500c-2.800 0-4.800-1-4.800-1.900 0-.5.600-1 1.100-1.100" stroke="#fff" stroke-width="1" fill="none"/>',
  sighted: '<path d="M1 8c2-3.300 4.400-4.800 7-4.800S13 4.700 15 8c-2 3.300-4.400 4.800-7 4.800S3 11.300 1 8z" fill="#fff"/><circle cx="8" cy="8" r="2.800" fill="#6a5210"/><circle cx="8" cy="8" r="1.100" fill="#fff"/>',
};

export const mark = (kind, size = 16) =>
  `<svg viewBox="0 0 16 16" width="${size}" height="${size}" aria-hidden="true">${MARKS[kind]}</svg>`;

// The map pin: a teardrop, its tip at the bottom middle, a mark in it and the
// number on a badge at its upper right.
export const pin = (kind, colour) => `<svg class="pin-body" viewBox="0 0 28 38" width="28" height="38" aria-hidden="true">
  <path d="M14 36C7 27 2 21 2 14a12 12 0 0 1 24 0c0 7-5 13-12 22z" fill="${colour}" stroke="#1b1208" stroke-width="2"/>
  <g transform="translate(6 6)">${mark(kind, 16).replace(/^<svg[^>]*>|<\/svg>$/g, '')}</g></svg>
  <b class="pin-number"></b>`;
