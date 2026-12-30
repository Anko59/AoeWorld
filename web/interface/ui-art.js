import { installSounds } from './sound/mixer.js';
import { initThemeArt, isThemeRole } from '/interface/theme/art.js';
import { frame, FRAME_SPECS, setFrameMode } from '/interface/panel-frame.js';
import { installCursors } from '/interface/controls/cursors.js';
import { portraitIds, trainingKinds, techIds, isUnit, wildlife } from '/interface/menu/catalog.js';
export { trainingKinds, techIds };
let catalog = null;
const pageImages = new Map(), sprites = new Map();
let artDone; export const artReady = new Promise(resolve => { artDone = resolve; });
function cropCanvas(art, region, size, image = pageImages.get(art?.page)) {
  if (!validArt(art)) return null;
  const [x, y, width, height] = region ?? [0, 0, art.width, art.height];
  if (!image) return null;
  const canvas = document.createElement('canvas');
  [canvas.width, canvas.height] = size ?? [width, height];
  const context = canvas.getContext('2d');
  if (!context) return null;
  context.imageSmoothingQuality = 'high';
  context.drawImage(image, art.x + x, art.y + y, width, height, 0, 0, canvas.width, canvas.height);
  return canvas;
}

export function kindSprite(kind, size = 64) {
  const id = portraitIds[kind];
  const key = `${id}:${size}`;
  if (!sprites.has(key)) {
    const sprite = cropCanvas(catalog?.units?.[id], undefined, [size, size]);
    if (sprite) sprites.set(key, sprite);
  }
  return sprites.get(key) ?? null;
}

// The resource icons of the top bar, for the far view.
export function resourceSprite(name) {
  const key = `resource:${name}`;
  if (!sprites.has(key)) {
    const sprite = cropCanvas(catalog?.resources?.[name], undefined, [48, 48]);
    if (sprite) sprites.set(key, sprite);
  }
  return sprites.get(key) ?? null;
}

// A menu icon references its sheet directly in SVG. Only the map and
// panel crops need pixels in script. Decode portrait sheets one at a time
// and close each as soon as its small portraits have been copied.
async function loadImage(page) {
  const image = new Image();
  image.src = `/asset-pack/${page}`;
  await image.decode();
  return image;
}

async function portraitSheet(page) {
  if (pageImages.has(page)) return pageImages.get(page);
  if (page.endsWith('.png') && typeof createImageBitmap === 'function') {
    try {
      const response = await fetch(`/asset-pack/${page}`);
      if (response.ok) return await createImageBitmap(await response.blob());
    } catch { /* Use the browser image decoder below. */ }
  }
  return loadImage(page);
}

async function prepareMapPortraits(data) {
  const pages = new Map();
  // A later match can install another civilisation's unit and building
  // codes. Keep both map sizes available without a decode on a draw frame.
  for (const [id, art] of Object.entries(data.units ?? {})) {
    if (!pages.has(art.page)) pages.set(art.page, []);
    pages.get(art.page).push([id, art]);
  }
  for (const [page, portraits] of pages) {
    const image = await portraitSheet(page);
    try {
      for (const [id, art] of portraits) for (const size of [64, 96]) {
        const sprite = cropCanvas(art, undefined, [size, size], image);
        if (sprite) sprites.set(`${id}:${size}`, sprite);
      }
    } finally { image.close?.(); }
  }
}

export const panelCrop = (role, region) => cropCanvas(catalog?.panels?.[role], region)?.toDataURL() ?? '';

async function panelUrl(role) {
  const canvas = cropCanvas(catalog?.panels?.[role]);
  if (!canvas) return null;
  const blob = await new Promise(resolve => canvas.toBlob(resolve));
  return blob && URL.createObjectURL(blob);
}
const fallback = name => `<svg class="icon fallback-icon" aria-hidden="true"><use href="/interface/icons.svg#${name}"></use></svg>`;
const validArt = art => art && /^(?:(?:buildings|civilisations)\/)?[\w-]+\.(png|svg)$/.test(art.page)
  && ['x','y','width','height','page_width','page_height'].every(key => Number.isInteger(art[key]) && art[key]>=0)
  && art.width>0 && art.height>0 && art.page_width<=2048 && art.page_height<=2048
  && art.x+art.width<=art.page_width && art.y+art.height<=art.page_height;
const original = art => `<svg class="icon original-icon" aria-hidden="true" viewBox="0 0 ${art.width} ${art.height}"><image href="/asset-pack/${art.page}" x="${-art.x}" y="${-art.y}" width="${art.page_width}" height="${art.page_height}"/></svg>`;
// Imported unit portraits leave their player-colour regions transparent, so the
// owner's colour behind the icon (--tint) fills exactly those regions. The scene
// renderer (aoe_rendering::player_colour) resolves each unit's colour, including
// the chosen-colour swap, and sends it packed as 0xRRGGBB; this only formats it.
const tintPattern = /^(?:#[0-9a-f]{3,8}|rgb\(\d{1,3}, ?\d{1,3}, ?\d{1,3}\))$/i;
export function playerTint(player, owned, packed) {
  if (player < 0) return '';
  if (owned || player === undefined) {
    const own = document.documentElement.style.getPropertyValue('--player-colour').trim();
    if (tintPattern.test(own)) return own;
  }
  if (Number.isInteger(packed) && packed > 0) return `rgb(${packed>>16&255},${packed>>8&255},${packed&255})`;
  return '';
}
export function icon(group, id, symbol='villager', alt=-1, tint='') {
  const art = catalog?.[group]?.[id] ?? catalog?.[group]?.[alt];
  const style = tintPattern.test(tint) ? ` style="--tint:${tint}"` : '';
  return `<span class="art-icon" data-ui-group="${group}" data-ui-id="${id}" data-ui-alt="${alt}"${style}>${validArt(art)?original(art):fallback(symbol)}</span>`;
}
export function entityIcon(kind, tint) {
  if (!kind) return icon('units', -1, 'soldier');
  if (kind==='Bridge') return icon('commands','build','towncenter');
  if (kind === 'Road') return icon('commands', 'repair', 'build');
  const symbol = kind === 'Villager' ? 'villager' : kind.includes('Ship') || kind.includes('Galley') ? 'ship'
    : isUnit(kind) ? 'soldier' : wildlife.has(kind) ? 'animal' : 'towncenter';
  return icon('units', portraitIds[kind] ?? -1, symbol, -1, isUnit(kind) ? (tint ?? playerTint()) : '');
}
// A manager's hero art, empty until the pack supplies it: nothing stands in.
export function portraitArt(kind, face) {
  const id = face ?? portraitIds[kind] ?? -1, art = catalog?.units?.[id];
  return `<span class="art-icon" data-ui-group="units" data-ui-id="${id}" data-native-only="true">${validArt(art)?original(art):''}</span>`;
}
// Officers use imported hero portraits only; absent art is never substituted.
export function companyIcon(kind) {
  if (kind === 4) return entityIcon('Engineer');
  const id = [432,200,198,170][kind], art = catalog?.units?.[id];
  return `<span class="art-icon" data-ui-group="units" data-ui-id="${id}" data-native-only="true">${validArt(art)?original(art):''}</span>`;
}
function hydrate() {
  for (const node of document.querySelectorAll('.art-icon')) {
    const group = catalog?.[node.dataset.uiGroup];
    const art = group?.[node.dataset.uiId] ?? group?.[node.dataset.uiAlt];
    if (validArt(art)) node.innerHTML=original(art);
  }
}
// Percentage atlas coordinates keep every crop correct as its panel resizes.
function background(art) {
  return { image:`url('/asset-pack/${art.page}')`,
    size:`${100*art.page_width/art.width}% ${100*art.page_height/art.height}%`,
    position:`${100*art.x/(art.page_width-art.width || 1)}% ${100*art.y/(art.page_height-art.height || 1)}%` };
}
function paintBackground(id, art) {
  if (!validArt(art)) return false;
  const { image, size, position } = background(art);
  Object.assign(document.getElementById(id).style, {
    backgroundImage: image, backgroundSize: size, backgroundPosition: position,
  });
  return true;
}
export function initArt() {
  document.documentElement.dataset.interfaceArt='fallback';
  installCursors();
  for (const node of document.querySelectorAll('#top-bar .counter>.icon, #top-bar .worker-count>.icon')) {
    const name=node.querySelector('use')?.getAttribute('href')?.split('#')[1];
    if (name) node.outerHTML=name==='villager' && !node.closest('.population')?entityIcon('Villager'):
      icon('resources',node.closest('.population')?'population':name,name);
  }
  for (const [selector,kind] of [['#idle-villagers>.icon','Villager'],['#idle-military>.icon','Militia'],['#town-center>.icon','TownCenter']]) {
    const node=document.querySelector(selector);if(node)node.outerHTML=entityIcon(kind);
  }
  Promise.all(['interface.json','buildings/interface.json','civilisations/interface.json'].map(path =>
    fetch(`/asset-pack/${path}`).then(response => response.ok?response.json():null).catch(() => null)
  )).then(async ([base, overlay, civilisations]) => {
    if (!base && !overlay && !civilisations) return;
    const { sounds, ...data } = base ?? {};
    installSounds(sounds);
    // The theme loads its own pages on demand: its art is not preloaded with the menu atlas.
    // Families and theme panels may come from either pack: the DE import writes
    // them to the buildings overlay, so a fresh pack has them only there.
    const families = data.families || overlay?.families ? { ...overlay?.families, ...data.families } : undefined;
    delete data.families;
    const themeArts = {};
    if (data.panels) { data.panels = {...data.panels}; for (const role of Object.keys(data.panels)) if (isThemeRole(role)) { themeArts[role] = data.panels[role]; delete data.panels[role]; } }
    for (const [pack, prefix, groups] of [
      [overlay, 'buildings', ['units','technologies','commands','resources','panels','cursors']],
      [civilisations, 'civilisations', ['units']],
    ]) for (const group of groups) if (pack?.[group])
        data[group]={...data[group],...Object.fromEntries(
          Object.entries(pack[group]).map(([id,art]) => [id,{...art,page:`${prefix}/${art.page}`}])
        )};
    // The buildings overlay carries theme panels too (already prefixed above):
    // move them out of the menu atlas so the theme loads them on demand.
    if (data.panels) for (const role of Object.keys(data.panels)) if (isThemeRole(role)) { themeArts[role] = data.panels[role]; delete data.panels[role]; }
    initThemeArt(themeArts, families);
    const arts=Object.values(data).flatMap(group => Object.values(group));
    if (!arts.length || !arts.every(validArt)) return;
    const cropsNeeded = [data.panels, data.resources, data.cursors].flatMap(group => Object.values(group ?? {}));
    await Promise.all([...new Set(cropsNeeded.map(art => art.page))].map(async page => {
      pageImages.set(page, await loadImage(page));
    }));
    await prepareMapPortraits(data);
    catalog=data;
    const buttonFace = await panelUrl('button');
    if (buttonFace) document.documentElement.style.setProperty('--ui-button-image', `url('${buttonFace}')`);
    const setup = document.getElementById('skirmish-form');
    if (setup) {
      const setupFrame = await panelUrl('portrait');
      if (setupFrame) setup.style.setProperty('--ui-setup-frame', 'url("' + setupFrame + '")');
    }
    hydrate();
    const sliders = ['track', 'fill', 'thumb', 'thumb-hover', 'thumb-active'];
    const crops = sliders.map(role => panelCrop('slider-' + role));
    if (crops.every(Boolean)) {
      sliders.forEach((role, index) => document.documentElement.style.setProperty('--slider-' + role, `url('${crops[index]}')`));
      document.getElementById('bottom-panel').dataset.sliderArt = 'native';
    }
    artDone();
    const menu = await panelUrl('menu-background');
    if (menu) document.documentElement.style.setProperty('--ui-menu-image', `url('${menu}')`);
    installCursors(catalog.cursors ?? {}, cropCanvas);
    const style = document.documentElement.dataset.interfaceStyle ?? 'western';
    const hasTop = paintBackground('top-bar', catalog.panels?.[`${style}-top`]);
    // The three bottom panels are drawn at their native size; the frame
    // module cuts each to its opaque bounds so no art is smaller than its box.
    const frames=await Promise.all(Object.entries(FRAME_SPECS).map(([role,spec]) => {
      const art=catalog.panels?.[`${style}-${role}`];
      return validArt(art)?frame(document.querySelector(spec.selector),art,pageImages.get(art.page),spec).catch(()=>null):null;
    }));
    const native=frames.every(Boolean);
    setFrameMode(native);
    // The native minimap frame is a 2:1 rhombus, the isometric projection itself.
    if (native && !document.getElementById('minimap').classList.contains('expanded')) document.getElementById('minimap-map').setAttribute('preserveAspectRatio','none');
    paintBackground('selection-portrait', catalog.panels?.portrait);
    document.documentElement.toggleAttribute('data-top-art', hasTop);
    document.documentElement.dataset.interfaceArt=native && hasTop ? 'original' : 'icons';
  }).catch(()=>{ /* A missing local pack retains the complete SVG interface. */ });
}
