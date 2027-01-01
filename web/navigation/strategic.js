import { initLayers } from '/navigation/layers.js';
import { ARMY_FIELDS, ARMY_LAYOUT_FIELDS, initTokens } from '/navigation/tokens.js';
import { initContacts } from '/navigation/contacts.js';
import { initReports } from '/navigation/reports/index.js';
import { initReveal } from '/navigation/reveal.js';
import { initCockpit } from '/navigation/cockpit.js';
import { paintTerrain } from '/navigation/landscape/terrain.js';
import { initGround } from '/navigation/landscape/ground/index.js';
import { initSettlements } from '/navigation/landscape/settlements.js';
import { CONTINENT_ZOOM, holdingOwner, initHoldings } from '/navigation/landscape/holdings.js';
import { initMapKey } from '/navigation/landscape/key.js';
import { initStanding } from '/navigation/landscape/standing.js';
import { artReady, kindSprite } from '/interface/ui-art.js';
import { buildingKind, onNativeCatalog } from '/interface/menu/catalog.js';
import { initSymbols } from '/navigation/landscape/layout/symbols.js';
import { initFallen } from '/navigation/landscape/heroes/fallen.js';
import { initProvinces } from '/navigation/landscape/provinces.js';
import { initIntelligence } from '/navigation/landscape/intelligence.js';
import { createSpace, observeHud } from '/navigation/landscape/space.js';
import { createPicture } from '/navigation/landscape/layout/picture.js';
import { createStill } from '/navigation/landscape/layout/still.js';
import { installSprites, onSprites } from '/navigation/landscape/sprites.js';
import { createDomains } from '/navigation/landscape/seats/domain.js';
import { parseSeats } from '/navigation/landscape/seats/rules.js';

// A backend-independent, cached strategic plane. The detailed renderer keeps
// its GPU/context alive, but emits no terrain, resources or sprites at these LODs.
export function initStrategic(fog, actors) {
  const initialScene = document.getElementById('scene');
  // Something behind the picture changed: the next frame draws it again. Many
  // changes can arrive between two frames, and a redraw here for each of them
  // held the page for seconds. The game's own frame draws them all at once with
  // its newest men; the page draws itself only when the game has not for a while.
  const PATIENCE_MS = 250;
  let waiting = false, played = -Infinity;
  const redraw = () => {
    if (previous !== '' || !lastState || canvas.hidden) return;
    // Only the game's own frames count as played.
    const last = played;
    frame(lastState); played = last;
  };
  const changed = () => {
    modelRevision++; previous = '';
    if (waiting) return;
    waiting = true;
    const look = () => {
      const left = played + PATIENCE_MS - performance.now();
      if (previous === '' && left > 0) { setTimeout(look, left); return; }
      waiting = false; redraw();
    };
    requestAnimationFrame(look);
  };
  const layout = observeHud(initialScene, changed);
  const canvas = document.createElement('canvas');
  canvas.id = 'strategic-scene';
  canvas.hidden = true;
  canvas.width = canvas.height = 1;
  canvas.setAttribute('aria-hidden', 'true');
  const label = document.createElement('div');
  label.id = 'strategic-label';
  label.hidden = true;
  initialScene.after(canvas, label);
  const context = canvas.getContext('2d', { alpha: false });
  let terrain = null, surveyed = null, terrainRevision = 0, previous = '', seatsSaid = '', redraws = 0;
  let previewKey = '';
  // `landRevision` counts the changes of who holds which land.
  let modelRevision = 0, landRevision = 0, landPaints = 0, lastState = null, realms = new Map(), land = new Map();
  // The diplomacy roster names every realm for the capital labels.
  window.addEventListener('aoe-seats', event => {
    const { viewer, seats } = event.detail;
    realms = new Map(); land = new Map();
    for (const [id, seat] of seats) {
      realms.set(id, seat.realm);
      const own = id === viewer;
      land.set(id, { own, hostile: !own && seat.stance === 0 });
    }
    landRevision++; symbols.restage(); changed();
  });
  let controlsVisible = null;
  // Reports of the realm; Go moves the camera at the zoom it has.
  const reports = initReports((x, y) => window.aoeNavigation?.views?.go(x, y));
  const tokens = initTokens(), contacts = initContacts(reports.sighted);
  const cockpit = initCockpit(() => { layout.invalidate(); changed(); }), reveal = initReveal();
  const buildingArt = kind => kindSprite(buildingKind(kind), 96);
  const settlements = initSettlements(buildingArt), holdingsLayer = initHoldings();
  const mapKey = initMapKey(), space = createSpace();
  // Alliance networks and strength come from the diplomacy scoreboard.
  const standing = initStanding(changed), fallen = initFallen(changed), groundLayer = initGround();
  const symbols = initSymbols({ fog, actors, settlements, tokens, contacts, standing, land: () => land, realms: () => realms, changed });
  onNativeCatalog(changed);
  artReady.then(changed);
  onSprites(changed);
  // The ground takes most of a redraw to paint: a pan moves it, and paints only what comes in.
  const domains = createDomains(), still = createStill(), groundPicture = createPicture();
  const provinces = initProvinces(changed, fog), intelligence = initIntelligence(changed), layers = initLayers(() => { changed(); redraw(); });
  cockpit.mount();
  function showControls(value) {
    if (controlsVisible === value) return;
    controlsVisible = value;
    if (value) layout.invalidate();
    tokens.show(value); layers.show(value); cockpit.show(value); reports.show(value);
    settlements.show(value); mapKey.show(value);
    window.aoeNavigation?.views?.show(value);
  }
  function planeOf([, , cx, cy, width, height, zoom]) {
    context.setTransform(64 * zoom, 32 * zoom, -64 * zoom, 32 * zoom,
      width / 2 - (cx - cy) * 64 * zoom, height / 2 - (cx + cy) * 32 * zoom);
  }
  function ground(state) {
    const [worldWidth, worldHeight, , , width, height] = state;
    if (canvas.width !== width || canvas.height !== height) {
      if (canvas.width !== width) canvas.width = width;
      if (canvas.height !== height) canvas.height = height;
      // Nominal RGBA backing bytes, excluding driver and compositor storage.
      canvas.dataset.workingBytes = String(width * height * 4);
    }
    planeOf(state);
    context.imageSmoothingEnabled = true;
    groundPicture.spoil(groundLayer.changes());
    groundPicture.draw(context, context.getTransform(), [terrainRevision, groundLayer.whole, worldWidth, worldHeight].join(),
      (to, matrix, box) => paintGround(to, matrix, box, state));
  }
  // The ground in `box`, some pixels of a picture whose plane lies at `matrix`.
  function paintGround(to, matrix, [x0, y0, x1, y1], [worldWidth, worldHeight, , , , , zoom, level]) {
    to.save();
    to.resetTransform();
    to.fillStyle = '#292929';
    to.fillRect(x0, y0, x1 - x0, y1 - y0);
    to.setTransform(matrix);
    to.imageSmoothingEnabled = true;
    const across = ((x0 + x1) / 2 - matrix.e) / (64 * zoom), down = ((y0 + y1) / 2 - matrix.f) / (32 * zoom);
    const part = [worldWidth, worldHeight, (down + across) / 2, (down - across) / 2, x1 - x0, y1 - y0, zoom, level];
    canvas.dataset.groundSquares = String(groundLayer.draw(to, part, () => {
      if (terrain) { to.drawImage(terrain, 0, 0, worldWidth, worldHeight); return; }
      to.fillStyle = '#383e3c';
      to.fillRect(0, 0, worldWidth, worldHeight);
    }));
    to.restore();
  }
  function paintFog(state) {
    if (fog.disabled) return;
    planeOf(state);
    context.imageSmoothingEnabled = false;
    context.drawImage(fog.canvas, 0, 0, state[0], state[1]);
  }
  function cover(scene) {
    if (scene.dataset.strategicCovered !== 'true') scene.dataset.strategicCovered = 'true';
    const terrainDraws = terrain ? '1' : '0';
    if (canvas.dataset.terrainDraws !== terrainDraws) canvas.dataset.terrainDraws = terrainDraws;
    canvas.dataset.redraws = String(++redraws);
  }
  function preview(state) {
    if (!context) return;
    const key = [...state, terrainRevision, fog.revision].join(',');
    if (key === previewKey) return;
    previewKey = key;
    previous = ''; lastState = null;
    ground(state); paintFog(state);
    if (!canvas.dataset.detailPreview) {
      canvas.dataset.detailPreview = 'true';
      canvas.hidden = false;
      label.textContent = 'Loading landscape detail';
      label.hidden = false;
    }
    cover(document.getElementById('scene'));
  }
  function frame(state) {
    // Renderer fallback replaces a context-bound canvas during startup.
    const scene = document.getElementById('scene');
    const [worldWidth, worldHeight, cx, cy, width, height, zoom, level] = state;
    const drawing = !!level || !!state[8];
    const lod = ['sprites', 'markers', 'map'][level];
    showControls(!!level);
    const showProvinces = !!level && layers.enabled.provinces;
    if (showProvinces) void provinces.load();
    if (level && layers.enabled.threats && !fog.disabled) void intelligence.poll(state);
    reveal.show(drawing, state);
    if (scene.dataset.lod !== lod) {
      scene.dataset.lod = lod;
      document.documentElement.dataset.lod = lod;
    }
    if (drawing) {
      if (canvas.hidden) canvas.hidden = false;
      if (label.hidden) label.hidden = false;
      const terrainStatus = terrain ? '' : ' · Terrain pending';
      const title = `${level === 2 ? 'Kingdom' : 'Province'} · ${worldWidth.toLocaleString()} × ${worldHeight.toLocaleString()} tiles · ${(zoom * 100).toPrecision(3)}%${terrainStatus}`;
      if (label.textContent !== title) label.textContent = title;
    }
    if (!drawing || !context) {
      previous = ''; symbols.clear();
      return false;
    }
    const now = played = performance.now();
    groundLayer.prepare(state, now);
    layout.sample(scene, now);
    const scale = layout.scale(width);
    const moved = symbols.refresh(actors.revision(), now, layers.enabled, worldWidth, worldHeight);
    // The men show as they were counted last: that they moved is no reason to draw
    // before the next count, which is one (`moved`), as are new last sightings.
    const key = [...state, terrainRevision, groundLayer.revision, fog.revision, modelRevision,
      scene.dataset.rallyPoint ?? ''].join(',');
    if (key === previous && !moved) return false;
    const started = performance.now();
    window.aoeTelemetry?.mark(10);
    previous = key;
    lastState = Array.from(state);
    previewKey = '';
    if (canvas.dataset.detailPreview) delete canvas.dataset.detailPreview;
    // Everything on the ground that no man changes. Each layer says itself when
    // it would look different, and any switch of the layers may change its look.
    const under = [...state, scale, terrainRevision, groundLayer.revision, landRevision, domains.revision,
      JSON.stringify(layers.enabled), layers.enabled.roads && tokens.roads, showProvinces && provinces.revision(state)].join(',');
    const plane = () => planeOf(state);
    const project = ([x, y]) => [width / 2 + (x - cx - y + cy) * 64 * zoom,
      height / 2 + (x - cx + y - cy) * 32 * zoom];
    const painted = still.draw(context, under, () => {
      ground(state);
      window.aoeTelemetry?.mark(17);
      window.aoeTelemetry?.mark(11);
      context.setTransform(1, 0, 0, 1, 0, 0);
      canvas.dataset.holdingRuns = String(holdingsLayer.draw(context, plane, zoom, layers.enabled.ownership, level, scale, land));
      context.setTransform(1, 0, 0, 1, 0, 0);
      canvas.dataset.provinceFills = String(showProvinces ? provinces.fills(context, state) : 0);
      canvas.dataset.provinceOwn = String(showProvinces ? provinces.own : 0);
      // A layer that is off lets go of its pictures, and of what changes meanwhile.
      if (!showProvinces) provinces.release();
      if (layers.enabled.roads) tokens.drawRoads(context, project, plane); else tokens.release();
      canvas.dataset.domains = String(level && layers.enabled.ownership ? domains.draw(context, plane, zoom, 1 / scale) : 0);
    });
    if (painted) canvas.dataset.landPaints = String(++landPaints);
    else {
      holdingsLayer.ahead();
      window.aoeTelemetry?.mark(17);
      window.aoeTelemetry?.mark(11);
    }
    context.imageSmoothingEnabled = true;
    context.setTransform(1, 0, 0, 1, 0, 0);
    mapKey.update(zoom, scale, layers.enabled);
    space.clear(width * scale, height * scale);
    // Once a town spans only a few symbols, reserve the settlement as a whole.
    const tiered = level === 2 || zoom <= .05;
    const holdings = settlements.draw(context, project, layers.enabled.ownership, width, height, scale, plane, zoom,
      space, tiered, layers.enabled);
    window.aoeTelemetry?.mark(18);
    window.aoeTelemetry?.mark(13);
    paintFog(state);
    context.setTransform(1, 0, 0, 1, 0, 0);
    window.aoeTelemetry?.mark(20);
    window.aoeTelemetry?.mark(11);
    canvas.dataset.provinceBorders = String(showProvinces ? provinces.borders(context, state, scale) : 0);
    const showThreats = level && layers.enabled.threats;
    if (!showThreats) {
      contacts.hide();
      intelligence.hide();
    }
    reports.draw(project, width, height, scale);
    // Symbols and names are drawn in CSS px. No menu moves a symbol: the menus
    // only keep names out from under them.
    const css = 1 / scale, view = { cx, cy, unit: 64 * zoom * scale, width: width * scale, height: height * scale };
    context.setTransform(css, 0, 0, css, 0, 0);
    const drawn = symbols.draw(context, { level, unit: view.unit, tiered, options: layers.enabled },
      scale, view, holdings.blocks, space, canvas);
    canvas.dataset.fallen = String(fallen.draw(context, ({ x, y }) => project([x, y]).map(at => at * scale), tokens.mine()));
    // Nothing is only a sighting while the whole map is in sight.
    if (showThreats && fog.disabled) intelligence.reset();
    else if (showThreats) {
      context.setTransform(1, 0, 0, 1, 0, 0);
      intelligence.draw(context, project, width, height, scale, space);
      context.setTransform(css, 0, 0, css, 0, 0);
    }
    layout.reserve(space);
    canvas.dataset.armyLabels = String(symbols.names(context, drawn.of, space, level === 2 && zoom < CONTINENT_ZOOM));
    context.setTransform(1, 0, 0, 1, 0, 0);
    canvas.dataset.threats = String(showThreats ? contacts.list(project, width, height) : 0);
    if (level === 2) {
      // Every realm in view carries its name on its land, the strongest largest
      // and starred.
      canvas.dataset.realmNames = String(layers.enabled.ownership
        ? holdingsLayer.labels(context, project, scale, zoom, space, colour => {
          const owner = holdingOwner(colour);
          if (space.namedRealms.has(owner)) return null;
          const name = realms.get(owner);
          return name ? { name, ...standing.weigh(owner) } : null;
        }) : 0);
    } else canvas.dataset.realmNames = '0';
    settlements.chips(context, scale);
    canvas.dataset.provinceLabels = String(showProvinces
      ? provinces.labels(context, project, state, scale, space) : 0);
    canvas.dataset.provinceVacancies = String(showProvinces ? provinces.vacancies : 0);
    // Rally flag for the selected production building. Rust publishes it on
    // #scene in fixed-point subunits (1024 per tile), so convert to tiles.
    canvas.dataset.rallyFlag = '0';
    const rally = (scene.dataset.rallyPoint ?? '').split(',').map(Number);
    if (layers.enabled.buildings && rally.length === 2 && rally.every(Number.isFinite)) {
      const [rx, ry] = project([rally[0] / 1024, rally[1] / 1024]);
      const flag = rx >= 0 && ry >= 0 && rx < width && ry < height
        && drawRally(context, space, rx, ry, scale);
      if (flag) {
        const [px, py] = flag;
        canvas.dataset.rallyFlag = '1';
        canvas.dataset.rallyFlagX = String(Math.round(px));
        canvas.dataset.rallyFlagY = String(Math.round(py));
      }
    }
    canvas.dataset.armyPlaces = String(cockpit.production.draw(context, project, scale));
    // Every symbol's screen disc (CSS px), by layer: the far view's layout contract.
    canvas.symbolLayout = { zoom, width: width * scale, boxes: space.boxes, failed: space.failed };
    window.aoeTelemetry?.mark(18);
    canvas.dataset.territory = 'server holdings clipped to explored tiles';
    canvas.dataset.fields = String(holdings.fields);
    canvas.dataset.settlements = String(holdings.icons + drawn.icons);
    canvas.dataset.sprites = String(holdings.sprites + drawn.sprites);
    canvas.dataset.borders = String(holdings.borders);
    // Retained GPU canvases can composite independently. Cover their whole
    // surface until the detailed renderer presents a complete replacement.
    cover(scene);
    canvas.dataset.frameMs = (performance.now() - started).toFixed(3);
    return true;
  }
  function pick(x, y) {
    if (canvas.hidden) return null;
    const scale = layout.scale(canvas.width);
    return settlements.pick(x, y) ?? symbols.pick(x * scale, y * scale);
  }
  function present() {
    if (canvas.hidden) return;
    delete document.getElementById('scene').dataset.strategicCovered;
    delete canvas.dataset.detailPreview;
    previewKey = ''; lastState = null;
    canvas.hidden = true;
    label.hidden = true;
    showControls(false);
    // A cinematic can draw buildings while the controls are already hidden.
    settlements.release();
    contacts.hide();
    intelligence.hide();
    reveal.show(false);
    if (canvas.width !== 1) canvas.width = canvas.height = 1;
    canvas.dataset.workingBytes = '4';
    provinces.release(); tokens.release(); symbols.release(); holdingsLayer.release(); still.clear(); groundPicture.clear(); groundLayer.release();
  }
  function update(a, e, b, c = [], portraits = [], watched) {
      contacts.update(c, fog.disabled, watched);
      if (tokens.update(a, e, b, portraits)) modelRevision++;
  }
  // The close view has loaded its ground sheets: paint the map in their colours.
  window.addEventListener('aoe-ground-colours', () => {
    if (!surveyed) return;
    terrain = paintTerrain(surveyed);
    groundLayer.raster(terrain ? surveyed : null);
    terrainRevision++; changed();
  });
  return { frame, pick, present, preview, installSprites, reports,
    visibleUnits: () => canvas.hidden || canvas.dataset.detailPreview ? null : symbols.represented,
    navigation: reveal.navigation, cameraLink: reveal.link, interrupt: reveal.interrupt, cinematic: reveal.active, skipReveal: reveal.skip, entity: tokens.entity, update, cockpit: cockpit.update, production: cockpit.production, building: cockpit.building, commerce: cockpit.commerce,
    // All arrays are the bounded, authorized HUD stream. Aggregate jobs once
    // at HUD cadence, rather than retaining Rust map implementations in WASM.
    receive(a, castles, b, c, workers, orders, watched) {
      window.aoeNavigation?.views?.armies(a);
      window.aoeCaptain?.roster?.(a, ARMY_FIELDS);
      const jobs = new Map(), homes = new Map(), destinations = new Map();
      for (let at = 0; at + 4 < workers.length; at += 5) {
        const id = workers[at], manager = workers[at + 1], job = workers[at + 2], idle = workers[at + 3], home = workers[at + 4];
        if (home >= 0) homes.set(home, id);
        if (manager < 0) continue;
        const counts = jobs.get(manager) ?? [0, 0, 0, 0, 0, 0];
        counts[5]++;
        if (job >= 0 && job < 4) counts[job]++;
        else if (idle) counts[4]++;
        jobs.set(manager, counts);
      }
      for (let at = 0; at + 2 < orders.length; at += 3) destinations.set(orders[at], [orders[at + 1], orders[at + 2]]);
      const armies = [], portraits = [], economy = [];
      for (let at = 0; at + ARMY_FIELDS <= a.length; at += ARMY_FIELDS) {
        const army = Array.from(a.slice(at, at + ARMY_LAYOUT_FIELDS));
        const target = army[3] ? destinations.get(army[0]) : null;
        army[8] = target?.[0] ?? NaN; army[9] = target?.[1] ?? NaN;
        armies.push(...army);
        portraits.push(army[0], a[at + ARMY_LAYOUT_FIELDS], a[at + ARMY_LAYOUT_FIELDS + 1]);
      }
      for (let at = 0; at + 7 < castles.length; at += 8) {
        const [id, x, y, selected, garrison, managed, residents, wait] = castles.slice(at, at + 8);
        const steward = garrison >= 0 ? garrison : homes.get(id);
        if (steward === undefined) continue;
        // Every man of yours is in the stream, so the crew can be counted when
        // the report leaves it out.
        const [f, w, g, s, resting, crew] = jobs.get(steward) ?? [0, 0, 0, 0, 0, -1];
        economy.push(id, steward, x, y, selected, managed < 0 ? crew : managed, residents, wait, f, w, g, s, resting);
      }
      update(armies, economy, b, c, portraits, watched);
    },
    zone(id, edges) {
      domains.zone(id, edges);
      modelRevision++;
    },
    // Sent at every HUD update; only a change is worth drawing the view again.
    seats(values) {
      const said = Array.from(values).join();
      if (said === seatsSaid) return;
      seatsSaid = said;
      const rows = parseSeats(values);
      domains.select(rows); tokens.seated(rows);
      modelRevision++; previous = '';
    },
    felled: groundLayer.felled,
    holdings(values, cell) { if (holdingsLayer.update(values, cell)) { landRevision++; modelRevision++; previous = ''; } },
    // All sites, or none and only the rows that `changed` and the ids that are `gone`.
    settlements(values, governed, changed = [], gone = []) {
      const others = [provinces, groundLayer.farms];
      const sites = values ? settlements.update(values, ...others) : settlements.patch(changed, gone, ...others);
      if (sites) actors.sites?.(settlements.rows());
      const held = provinces.buildings(sites ? settlements.rows() : null, governed, true);
      if (sites || held) { modelRevision++; previous = ''; }
    },
    provinceMap(hash) {
      layers.provinces(Boolean(hash)); provinces.reset(hash); symbols.resources.map(hash);
      groundLayer.reset(hash);
      modelRevision++;
      previous = '';
    },
    reset() {
      controlsVisible = null;
      realms.clear(); land.clear();
      cockpit.reset(); reveal.reset();
      window.aoeCaptain?.roster?.([], ARMY_FIELDS);
      settlements.reset(); actors.sites?.(settlements.rows());
      groundLayer.farms.clear(); provinces.buildings(settlements.rows()); holdingsLayer.reset(); symbols.reset(); fallen.reset(); standing.reset();
      landRevision++; seatsSaid = ''; domains.reset(); tokens.seated([]); tokens.update([], [], []); contacts.reset(); reports.reset();
      intelligence.reset();
      modelRevision++; previous = '';
    },
    terrain(raster) {
      surveyed = raster;
      const started = performance.now();
      window.aoeTelemetry?.mark(10);
      try {
        terrain = raster ? paintTerrain(raster) : null;
        groundLayer.raster(terrain ? raster : null);
      } finally {
        window.aoeTelemetry?.mark(17);
      }
      canvas.dataset.terrainBuildMs = (performance.now() - started).toFixed(3);
      canvas.dataset.terrainBytes = String(terrain ? terrain.width * terrain.height * 4 : 0);
      canvas.dataset.relief = terrain ? 'source-shaded' : 'schematic';
      terrainRevision++;
    },
    // One of your Captains died at tile (x, y).
    fallen: fallen.add,
    charted: () => symbols.resources.charted,
    resources: symbols.resources.add,
    depleted: symbols.resources.remove,
    // Foreign men seen anywhere on the map, beyond the detailed stream.
    forces: symbols.forces,
  };
}

function drawRally(context, space, x, y, scale) {
  const flag = space.place(x * scale, y * scale, 13, 18, 3, -5, 'rally');
  if (!flag) return null;
  const u = 1 / scale;
  const [px, py] = flag;
  const rx = px * u, ry = py * u;
  context.setTransform(1, 0, 0, 1, 0, 0);
  if (rx !== x || ry !== y) {
    context.beginPath(); context.moveTo(rx, ry); context.lineTo(x, y);
    context.strokeStyle = '#66390e'; context.lineWidth = 3 * u; context.stroke();
    context.strokeStyle = '#ffd94a'; context.lineWidth = 1.5 * u; context.stroke();
    context.beginPath(); context.arc(x, y, 3 * u, 0, Math.PI * 2);
    context.fillStyle = '#ffd94a'; context.fill();
    context.strokeStyle = '#66390e'; context.stroke();
  }
  context.beginPath();
  context.moveTo(rx, ry);
  context.lineTo(rx, ry - 16 * u);
  context.lineTo(rx + 11 * u, ry - 12 * u);
  context.lineTo(rx, ry - 8 * u);
  context.closePath();
  context.fillStyle = '#ffd94a';
  context.strokeStyle = '#66390e';
  context.lineWidth = 1.2 * u;
  context.fill();
  context.stroke();
  return flag;
}
