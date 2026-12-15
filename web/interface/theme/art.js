// The interface theme's art (#1983): publishes the current civilisation family's
// frames, shield and the shared planks, icons and banners as CSS variables on
// <html>. A family always switches as a whole; without a pack nothing is set.
const FAMILY_ROLE = /^[A-Z]+-(?:topbar|resource-panel|menu-panel|parchment|stone|table|shield-.+)$/;
const SHARED_ROLE = /^(?:plank-.+|slip|parchment-large|close(?:-hover)?|check-o(?:n|ff)|header-ornament|tier-.+|loading-bar|icon-.+|stat-.+)$/;
const BANNER_ROLE = /^banner-.+$/;
// Roles the theme owns: the pack's other panels belong to the bottom menu.
export const isThemeRole = role => FAMILY_ROLE.test(role) || SHARED_ROLE.test(role) || BANNER_ROLE.test(role);

const FAMILY_VARIABLES = {
  topbar: '--ui-topbar', 'resource-panel': '--ui-resource-panel', 'menu-panel': '--ui-menu-panel',
  parchment: '--ui-frame-parchment', stone: '--ui-frame-stone', table: '--ui-frame-table',
};
const AGES = ['dark', 'feudal', 'castle', 'imperial'];
const BANNERS = {
  blue: [47, 98, 216], red: [200, 40, 40], green: [48, 160, 64], yellow: [230, 200, 40],
  cyan: [40, 200, 210], purple: [150, 60, 190], grey: [140, 140, 140], orange: [230, 130, 30],
};
const root = document.documentElement;
const validArt = art => art && ['x', 'y', 'width', 'height', 'page_width', 'page_height'].every(key => Number.isInteger(art[key]) && art[key] >= 0)
  && /^(?:(?:buildings|civilisations)\/)?[\w-]+\.(?:png|svg)$/.test(art.page) && art.width > 0 && art.height > 0 && art.page_width <= 2048 && art.page_height <= 2048
  && art.x + art.width <= art.page_width && art.y + art.height <= art.page_height;

// Remember the civilisation the player is looking at (setup choice, then the
// match seat); the theme follows it.
export function announceCivilisation(name) {
  if ((root.dataset.civilisation ?? '') === (name ?? '')) return;
  root.dataset.civilisation = name ?? '';
  document.dispatchEvent(new CustomEvent('aoe:civilisation-chosen'));
}

export function initThemeArt(arts, families) {
  if (!arts?.['WEST-topbar'] || !families) return;
  const pages = new Map();
  const page = name => {
    if (!pages.has(name)) pages.set(name, new Promise((resolve, reject) => {
      const image = new Image(); image.onload = () => resolve(image); image.onerror = reject; image.src = `/asset-pack/${name}`;
    }));
    return pages.get(name);
  };
  async function url(role) {
    const art = arts[role];
    if (!validArt(art)) return null;
    const canvas = document.createElement('canvas');
    canvas.width = art.width; canvas.height = art.height;
    canvas.getContext('2d').drawImage(await page(art.page), art.x, art.y, art.width, art.height, 0, 0, art.width, art.height);
    const blob = await new Promise(resolve => canvas.toBlob(resolve));
    return blob && URL.createObjectURL(blob);
  }
  const css = value => (value ? `url('${value}')` : '');
  let owned = new Map();     // variable -> object URL of the current family
  let family = null, age = 'dark', token = 0, sharedDone = false;
  const bannerName = () => {
    const match = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(root.style.getPropertyValue('--player-colour').trim());
    if (!match) return 'blue';
    const rgb = match.slice(1).map(hex => parseInt(hex, 16));
    return Object.entries(BANNERS).sort((a, b) => dist(a[1], rgb) - dist(b[1], rgb))[0][0];
  };
  const dist = (a, b) => a.reduce((sum, value, index) => sum + (value - b[index]) ** 2, 0);

  async function load(entries) {
    const urls = await Promise.all(entries.map(([, role]) => url(role)));
    return entries.map(([variable], index) => [variable, urls[index]]);
  }
  const release = map => { for (const value of map.values()) if (value) URL.revokeObjectURL(value); };
  const publish = (map, previous) => {
    for (const [variable, value] of map) root.style.setProperty(variable, css(value));
    for (const variable of previous.keys()) if (!map.has(variable)) root.style.removeProperty(variable);
  };

  async function apply(next) {
    const mine = ++token;
    const entries = Object.entries(FAMILY_VARIABLES).map(([piece, variable]) =>
      [variable, `${next}-${piece === 'table' && !arts[`${next}-table`] ? 'parchment' : piece}`]);
    entries.push(['--ui-shield', `${next}-shield-${age}`], ['--ui-shield-hover', `${next}-shield-${age}-hover`],
      ['--ui-banner', `banner-${bannerName()}`]);
    const sharedEntries = sharedDone ? [] : Object.keys(arts).filter(role => SHARED_ROLE.test(role)).map(role => [`--ui-${role}`, role]);
    const [loaded, loadedShared] = await Promise.all([load(entries), load(sharedEntries)]);
    pages.clear();
    const mapped = new Map(loaded);
    const core = Object.values(FAMILY_VARIABLES);
    // Never mix families: a family missing any core piece is not applied.
    if (mine !== token || core.some(variable => !mapped.get(variable))) {
      release(mapped); release(new Map(loadedShared));
      return;
    }
    if (!sharedDone) { publish(new Map(loadedShared), new Map()); sharedDone = true; }
    publish(mapped, owned);
    release(owned);
    owned = mapped;
    family = next;
    root.dataset.uiFamily = next;
    root.dataset.themeArt = 'original';
  }
  async function swapShield() {
    const mine = token;
    const [[, a], [, b]] = await load([['--ui-shield', `${family}-shield-${age}`], ['--ui-shield-hover', `${family}-shield-${age}-hover`]]);
    if (mine !== token || !a) { URL.revokeObjectURL(a); URL.revokeObjectURL(b); return; }
    for (const [variable, value] of [['--ui-shield', a], ['--ui-shield-hover', b]]) {
      const old = owned.get(variable);
      root.style.setProperty(variable, css(value));
      if (old) URL.revokeObjectURL(old);
      owned.set(variable, value);
    }
    pages.clear();
  }

  const wanted = () => {
    const name = root.dataset.civilisation;
    const code = name && families[name];
    return arts[`${code}-topbar`] ? code : 'WEST';
  };
  const follow = () => { const next = wanted(); if (next !== family) apply(next).catch(() => {}); };
  document.addEventListener('aoe:civilisation-chosen', follow);
  const label = document.getElementById('age-name');
  const readAge = () => {
    const found = AGES.find(name => new RegExp(name, 'i').test(label?.textContent ?? ''));
    if (!found || found === age) return;
    age = found;
    if (family) swapShield().catch(() => {});
  };
  if (label) { new MutationObserver(readAge).observe(label, { childList: true, characterData: true, subtree: true }); readAge(); }
  // The banner follows the player colour chosen on the setup screen.
  let banner = bannerName();
  new MutationObserver(() => {
    const next = bannerName();
    if (next === banner) return;
    banner = next;
    url(`banner-${next}`).then(value => {
      if (!value || banner !== next) return;
      const old = owned.get('--ui-banner');
      root.style.setProperty('--ui-banner', css(value));
      owned.set('--ui-banner', value);
      if (old) URL.revokeObjectURL(old);
    }).catch(() => {});
  }).observe(root, { attributes: true, attributeFilter: ['style'] });
  apply(wanted()).catch(() => {});
}
