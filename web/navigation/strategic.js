import { initLayers } from '/navigation/layers.js';
import { ARMY_FIELDS, ARMY_LAYOUT_FIELDS, initTokens } from '/navigation/tokens.js';
import { initContacts } from '/navigation/contacts.js';
import { initReports } from '/navigation/reports/index.js';
import { initReveal } from '/navigation/reveal.js';
import { initCockpit } from '/navigation/cockpit.js';
import { paintTerrain } from '/navigation/landscape/terrain.js';
import { initSettlements } from '/navigation/landscape/settlements.js';
import { CONTINENT_ZOOM, holdingOwner, initHoldings } from '/navigation/landscape/holdings.js';
import { initMapKey } from '/navigation/landscape/key.js';
import { drawUnits, planUnits } from '/navigation/landscape/units.js';
import { actorColour } from '/minimap.js';
import { FALLEN_MS, drawMedallion, medallionsReady } from '/navigation/landscape/heroes/medallion.js';
import { findFights, paintFights, placeFights } from '/navigation/landscape/fights.js';
import { initUnitGroups } from '/navigation/landscape/groups.js';
import { initStanding } from '/navigation/landscape/standing.js';
import { artReady, kindSprite } from '/interface/ui-art.js';
import { buildingKind, onNativeCatalog, unitKind } from '/interface/menu/catalog.js';
import { initResourceMarkers } from '/navigation/landscape/resources.js';
import { initProvinces } from '/navigation/landscape/provinces.js';
import { initIntelligence } from '/navigation/landscape/intelligence.js';
import { createSpace, observeHud } from '/navigation/landscape/space.js';
import { installSprites, onSprites } from '/navigation/landscape/sprites.js';
import { initSeats } from '/navigation/landscape/seats/index.js';

// A backend-independent, cached strategic plane. The detailed renderer keeps
// its GPU/context alive, but emits no terrain, resources or sprites at these LODs.
export function initStrategic(fog, actors) {
  const initialScene = document.getElementById('scene');
  const layout = observeHud(initialScene, () => {
    modelRevision++;
    if (lastState && !canvas.hidden) frame(lastState);
  });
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
  let terrain = null, terrainRevision = 0, previous = '', redraws = 0, picks = [], pickRadius = 0;
  let previewKey = '';
  let representedUnits = 0;
  let resources = [], resourceRevision = 0;
  const knownResources = [new Map(), new Map()], retiredResources = new Set();
  const refreshResources = () => {
    resources = knownResources.flatMap(cache => [...cache.values()]);
    resourceRevision++;
    previous = '';
  };
  let resourceSnapshot = false;
  let modelRevision = 0, lastState = null, realms = new Map(), land = new Map();
  // The diplomacy roster names every realm for the capital labels.
  window.addEventListener('aoe-seats', event => {
    const { viewer, seats } = event.detail;
    realms = new Map(); land = new Map();
    const used = new Set([seats.get(viewer)?.colour]);
    for (const [id, seat] of seats) {
      realms.set(id, seat.realm);
      // Large matches cycle through the palette. Give repeated colours
      // distinct hues without ever reassigning the viewer’s own colour.
      const own = id === viewer;
      const tint = !own && used.has(seat.colour) ? `hsl(${id * 137.508} 80% 58%)` : null;
      used.add(seat.colour);
      land.set(id, { own, hostile: !own && seat.stance === 0, tint });
    }
    modelRevision++; previous = '';
    if (lastState && !canvas.hidden) frame(lastState);
  });
  let controlsVisible = null;
  // Reports of the realm; Go moves the camera at the zoom it has.
  const reports = initReports((x, y) => window.aoeNavigation?.views?.go(x, y));
  const tokens = initTokens(), contacts = initContacts(reports.sighted);
  const cockpit = initCockpit(() => { layout.invalidate(); modelRevision++; previous = ''; if (lastState) frame(lastState); }), reveal = initReveal();
  const buildingArt = kind => kindSprite(buildingKind(kind), 96);
  const settlements = initSettlements(buildingArt), holdingsLayer = initHoldings();
  const mapKey = initMapKey(), space = createSpace(), unitGroups = initUnitGroups();
  let fightSource = null, fightList = [];
  // Alliance networks and strength come from the diplomacy scoreboard.
  const standing = initStanding(() => {
    fightSource = null; modelRevision++; previous = '';
    if (lastState && !canvas.hidden) frame(lastState);
  });
  const fightsOf = groups => {
    if (groups !== fightSource) { fightSource = groups; fightList = findFights(groups, standing.teamOf); }
    return fightList;
  };
  const resourceMarkers = initResourceMarkers();
  const portrait = kind => kindSprite(unitKind(kind));
  onNativeCatalog(() => { modelRevision++; if (lastState && !canvas.hidden) frame(lastState); });
  artReady.then(() => { modelRevision++; if (lastState && !canvas.hidden) frame(lastState); });
  medallionsReady.then(() => { modelRevision++; if (lastState && !canvas.hidden) frame(lastState); });
  // Your Generals that died: the place and the moment it stops showing.
  let fallen = [];
  onSprites(() => { modelRevision++; previous = ''; if (lastState && !canvas.hidden) frame(lastState); });
  const layerChanged = () => {
    modelRevision++;
    if (lastState) frame(lastState);
  };
  const seatLayer = initSeats(() => { modelRevision++; previous = ''; if (lastState && !canvas.hidden) frame(lastState); });
  const seatMarks = [];
  const provinces = initProvinces(layerChanged);
  const intelligence = initIntelligence(layerChanged);
  const layers = initLayers(layerChanged);
  cockpit.mount();
  function showControls(value) {
    if (controlsVisible === value) return;
    controlsVisible = value;
    if (value) layout.invalidate();
    tokens.show(value); layers.show(value); cockpit.show(value); reports.show(value);
    settlements.show(value); mapKey.show(value);
    window.aoeNavigation?.views?.show(value);
  }
  function ground(state) {
    const [worldWidth, worldHeight, cx, cy, width, height, zoom, level] = state;
    if (canvas.width !== width || canvas.height !== height) {
      if (canvas.width !== width) canvas.width = width;
      if (canvas.height !== height) canvas.height = height;
      // Nominal RGBA backing bytes, excluding driver and compositor storage.
      canvas.dataset.workingBytes = String(width * height * 4);
    }
    context.setTransform(1, 0, 0, 1, 0, 0);
    context.fillStyle = '#292929';
    context.fillRect(0, 0, width, height);
    const plane = () => context.setTransform(64 * zoom, 32 * zoom, -64 * zoom, 32 * zoom,
      width / 2 - (cx - cy) * 64 * zoom, height / 2 - (cx + cy) * 32 * zoom);
    plane();
    context.imageSmoothingEnabled = true;
    if (terrain) context.drawImage(terrain, 0, 0, worldWidth, worldHeight);
    else {
      context.fillStyle = '#383e3c';
      context.fillRect(0, 0, worldWidth, worldHeight);
    }
    return plane;
  }
  function paintFog(state, plane) {
    if (fog.disabled) return;
    plane();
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
    paintFog(state, ground(state));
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
    if (level) void provinces.load();
    if (level && layers.enabled.threats) void intelligence.poll(state);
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
      previous = ''; picks = [];
      return false;
    }
    const revision = actors.revision(), now = performance.now();
    layout.sample(scene, now);
    const scale = layout.scale(width);
    const camera = [cx, cy, width, height, zoom, scale].join(',');
    const regroup = (layers.enabled.armies || layers.enabled.economy) && unitGroups.ready(revision, now);
    const resourceSource = `${resourceRevision},${terrainRevision},${fog.revision}`;
    const remapResources = layers.enabled.resources && resourceMarkers.ready(resourceSource, camera, now);
    const key = [...state, terrainRevision, revision, fog.revision, resourceRevision, modelRevision,
      layers.enabled.threats ? contacts.revision() : 0, scene.dataset.rallyPoint ?? ''].join(',');
    if (key === previous && !regroup && !remapResources) return false;
    const started = performance.now();
    window.aoeTelemetry?.mark(10);
    previous = key;
    lastState = Array.from(state);
    previewKey = '';
    if (canvas.dataset.detailPreview) delete canvas.dataset.detailPreview;
    const plane = ground(state);
    window.aoeTelemetry?.mark(17);
    window.aoeTelemetry?.mark(11);
    const project = ([x, y]) => [width / 2 + (x - cx - y + cy) * 64 * zoom,
      height / 2 + (x - cx + y - cy) * 32 * zoom];
    pickRadius = 22;
    if (regroup) unitGroups.update(actors.records(), revision, now);
    context.setTransform(1, 0, 0, 1, 0, 0);
    mapKey.update(zoom, scale, layers.enabled);
    canvas.dataset.holdingRuns = String(holdingsLayer.draw(context, plane, zoom, layers.enabled.ownership, level, scale, land));
    context.setTransform(1, 0, 0, 1, 0, 0);
    canvas.dataset.provinceFills = String(level ? provinces.fills(context, state, scale) : 0);
    if (layers.enabled.roads) tokens.drawRoads(context, project, plane);
    canvas.dataset.domains = String(level && layers.enabled.ownership ? seatLayer.drawDomains(context, state, scale, project) : 0);
    context.setTransform(1, 0, 0, 1, 0, 0);
    // One screen-space grid arbitrates every symbol: HUD, places, army symbols.
    space.clear(width * scale, height * scale); layout.reserve(space);
    const continent = level === 2 && zoom < CONTINENT_ZOOM;
    // Once a town spans only a few symbols, reserve the settlement as a whole.
    const tiered = level === 2 || zoom <= .05;
    const holdings = settlements.draw(context, project, layers.enabled.ownership, width, height, scale, plane, zoom,
      space, tiered, layers.enabled);
    if (tiered && layers.enabled.buildings) Object.assign(holdings, settlements.bases(context, project, width, height, scale, space, realms, continent, level === 1));
    const hosts = unitGroups.visible(project, width, height, zoom, cx, cy, scale,
      layers.enabled.armies, layers.enabled.economy);
    const { entries, cards } = planUnits(context, hosts, project, width, height, scale, space, settlements.homes(),
      items => tokens.plan(project, layers.enabled, scale, width, height, space, items));
    canvas.dataset.seats = String(level && layers.enabled.ownership
      ? seatLayer.draw(context, project, width, height, scale, space, '#' + tokens.mine().toString(16).padStart(6, '0'), seatMarks) : 0);
    canvas.seatMarks = seatMarks;
    context.setTransform(1, 0, 0, 1, 0, 0);
    if (remapResources) resourceMarkers.update(state, scale, project, fog, resources, resourceSource, camera, now);
    resourceMarkers.begin(space);
    const resourceOn = layers.enabled.resources;
    canvas.dataset.forests = String(resourceOn ? resourceMarkers.drawForests(context, project, scale, width, height) : 0);
    canvas.dataset.fishingGrounds = String(resourceOn ? resourceMarkers.drawFishingGrounds(context, project, scale, width, height) : 0);
    if (resourceOn) resourceMarkers.drawDeposits(context, project, scale, width, height);
    window.aoeTelemetry?.mark(18);
    window.aoeTelemetry?.mark(13);
    paintFog(state, plane);
    context.setTransform(1, 0, 0, 1, 0, 0);
    window.aoeTelemetry?.mark(20);
    window.aoeTelemetry?.mark(11);
    const showProvinces = !!level;
    canvas.dataset.provinceBorders = String(showProvinces ? provinces.borders(context, state, scale) : 0);
    const showThreats = level && layers.enabled.threats;
    if (!showThreats) {
      contacts.hide();
      intelligence.hide();
    } else {
      intelligence.draw(context, project, width, height, scale, space);
    }
    reports.draw(project, width, height, scale);
    canvas.dataset.threats = String(showThreats ? contacts.draw(context, project, width, height, scale, space) : 0);
    tokens.draw(context, project, scale, cards.stewards(), portrait);
    if (level === 2) {
      // Every realm in view carries its name on its land, the strongest largest
      // and starred. They take their space before fights and host names.
      canvas.dataset.realmNames = String(layers.enabled.ownership
        ? holdingsLayer.labels(context, project, scale, zoom, space, colour => {
          const owner = holdingOwner(colour);
          if (space.namedRealms.has(owner)) return null;
          const name = realms.get(owner);
          return name ? { name, ...standing.weigh(owner) } : null;
        }) : 0);
    } else canvas.dataset.realmNames = '0';
    const groups = layers.enabled.armies ? unitGroups.contacts() : [];
    let labels = 0;
    // Fight badges take their space before optional host names.
    const fightMarks = level ? placeFights(context, fightsOf(groups), project, width, height, scale, space, continent) : [];
    canvas.dataset.fights = String(fightMarks.length);
    ({ picks, representedUnits, labels } = drawUnits(context, hosts, project, width, height, scale,
      space, portrait, realms, [], entries));
    paintFights(context, fightMarks, scale);
    fallen = fallen.filter(grave => grave.until > now);
    for (const grave of fallen) {
      const [gx, gy] = project(grave.world);
      if (gx >= 0 && gy >= 0 && gx < width && gy < height) drawMedallion(context, gx, gy, 38, 'general', true, actorColour(tokens.mine()), 1 / scale, true);
    }
    canvas.dataset.fallen = String(fallen.length);
    canvas.dataset.armyLabels = String(labels);
    settlements.chips(context, scale);
    canvas.dataset.provinceLabels = String(showProvinces
      ? provinces.labels(context, project, width, height, scale, zoom, space) : 0);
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
    // Every symbol's screen disc (CSS px), by layer: the far view's layout contract.
    canvas.symbolLayout = { zoom, width: width * scale, boxes: space.boxes, failed: space.failed };
    canvas.dataset.symbols = JSON.stringify([...resourceMarkers.rects(), ...(holdings.symbols ?? []),
      ...picks.map(p => ({ layer: 'units', lane: p.lane, x: p.x * scale, y: p.y * scale, r: p.r, count: p.count }))]);
    window.aoeTelemetry?.mark(18);
    canvas.dataset.resources = String(resources.length);
    canvas.dataset.clusters = String(picks.length);
    canvas.dataset.territory = 'server holdings clipped to explored tiles';
    canvas.dataset.fields = String(holdings.fields);
    canvas.dataset.settlements = String(holdings.icons);
    canvas.dataset.sprites = String(holdings.sprites);
    canvas.dataset.borders = String(holdings.borders);
    // Retained GPU canvases can composite independently. Cover their whole
    // surface until the detailed renderer presents a complete replacement.
    cover(scene);
    canvas.dataset.picks = JSON.stringify(picks.map(p => ({ x: p.x * scale, y: p.y * scale, count: p.count, kind: p.kind, class: p.class, art: p.art, hostile: p.hostile, medal: p.medal, pewter: p.pewter })));
    canvas.dataset.frameMs = (performance.now() - started).toFixed(3);
    return true;
  }
  function pick(x, y) {
    if (canvas.hidden) return null;
    const settlement = settlements.pick(x,y);
    if (settlement) return settlement;
    let nearest = null, distance = Infinity;
    for (const pixel of picks) {
      const dx = x - pixel.x, dy = y - pixel.y;
      const next = dx * dx + dy * dy;
      // A direct hit beats the forgiving target around a nearby marker.
      if (next <= pixel.radius * pixel.radius) return pixel.world;
      if (next < distance && Math.abs(dx) <= pickRadius && Math.abs(dy) <= pickRadius) {
        nearest = pixel.world; distance = next;
      }
    }
    return nearest;
  }
  function present() {
    if (canvas.hidden) return;
    delete document.getElementById('scene').dataset.strategicCovered;
    delete canvas.dataset.detailPreview;
    previewKey = ''; lastState = null;
    canvas.hidden = true;
    label.hidden = true;
    showControls(false);
    contacts.hide();
    intelligence.hide();
    reveal.show(false);
    if (canvas.width !== 1) canvas.width = canvas.height = 1;
    canvas.dataset.workingBytes = '4';
  }
  function update(a, e, b, c = [], portraits = []) {
      contacts.update(c);
      if (tokens.update(a, e, b, portraits)) modelRevision++;
  }
  return { frame, pick, present, preview, installSprites, reports,
    visibleUnits: () => canvas.hidden || canvas.dataset.detailPreview ? null : representedUnits,
    navigation: reveal.navigation, cameraLink: reveal.link, interrupt: reveal.interrupt, cinematic: reveal.active, skipReveal: reveal.skip, entity: tokens.entity, update, cockpit: cockpit.update, production: cockpit.production, building: cockpit.building, commerce: cockpit.commerce,
    // All arrays are the bounded, authorized HUD stream. Aggregate jobs once
    // at HUD cadence, rather than retaining Rust map implementations in WASM.
    receive(a, castles, b, c, workers, orders) {
      window.aoeNavigation?.views?.armies(a);
      const jobs = new Map(), homes = new Map(), destinations = new Map();
      for (let at = 0; at + 4 < workers.length; at += 5) {
        const [id, manager, job, idle, home] = workers.slice(at, at + 5);
        if (home >= 0) homes.set(home, id);
        if (manager < 0) continue;
        const counts = jobs.get(manager) ?? [0, 0, 0, 0, 0];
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
        economy.push(id, steward, x, y, selected, managed, residents, wait, ...(jobs.get(steward) ?? [0, 0, 0, 0, 0]));
      }
      update(armies, economy, b, c, portraits);
    },
    zone(id, vassal, edges) {
      seatLayer.zone(id, vassal, edges);
      modelRevision++;
    },
    seats(values) { seatLayer.update(values); modelRevision++; previous = ''; },
    holdings(values, cell) { if (holdingsLayer.update(values, cell)) { modelRevision++; previous = ''; } },
    settlements(values, governed) {
      const changedRows = provinces.buildings(values, governed);
      if (settlements.update(values) || changedRows) { modelRevision++; previous = ''; }
    },
    provinceMap(hash) {
      provinces.reset(hash);
      modelRevision++;
      previous = '';
    },
    reset() {
      controlsVisible = null;
      realms.clear(); land.clear();
      cockpit.reset(); reveal.reset();
      settlements.reset(); holdingsLayer.reset(); unitGroups.reset(); standing.reset();
      seatLayer.reset(); tokens.update([], [], []); contacts.reset(); reports.reset(); resources = [];
      intelligence.reset();
      knownResources.forEach(cache => cache.clear());
      retiredResources.clear(); resourceSnapshot = false; resourceRevision++;
      modelRevision++; previous = '';
    },
    terrain(raster) {
      const started = performance.now();
      window.aoeTelemetry?.mark(10);
      try {
        terrain = raster ? paintTerrain(raster) : null;
        resourceMarkers.terrain(terrain ? raster : null);
      } finally {
        window.aoeTelemetry?.mark(17);
      }
      canvas.dataset.terrainBuildMs = (performance.now() - started).toFixed(3);
      canvas.dataset.terrainBytes = String(terrain ? terrain.width * terrain.height * 4 : 0);
      canvas.dataset.relief = terrain ? 'source-shaded' : 'schematic';
      terrainRevision++;
    },
    // One of your Generals died at tile (x, y): his medallion stays there for a minute.
    fallen(x, y) {
      if (!Number.isFinite(x) || !Number.isFinite(y)) return;
      fallen.push({ world: [x, y], until: performance.now() + FALLEN_MS });
      modelRevision++;
      if (lastState && !canvas.hidden) frame(lastState);
      setTimeout(() => { modelRevision++; if (lastState && !canvas.hidden) frame(lastState); }, FALLEN_MS + 50);
    },
    resources(values) {
      if (resourceSnapshot || typeof values?.length !== 'number') return;
      let changed = false;
      for (let at = 0; at + 4 < values.length; at += 5) {
        const kind = values[at], x = values[at + 1], y = values[at + 2], low = values[at + 3], high = values[at + 4];
        if (![kind, x, y, low, high].every(Number.isFinite)) continue;
        const cache = knownResources[Number(kind === 1)];
        const key = `${high}:${low}`, old = cache.get(key);
        const same = old?.kind === kind && old.world[0] === x && old.world[1] === y;
        if (!same) changed = true;
        cache.delete(key);
        cache.set(key, same ? old : { kind, world: [x, y] });
      }
      if (changed) refreshResources();
    },
    depleted(ids, begin, complete) {
      if (begin) { retiredResources.clear(); resourceSnapshot = !complete; }
      for (let at = 0; at + 1 < ids.length; at += 2) {
        const key = `${ids[at + 1]}:${ids[at]}`;
        if (knownResources.some(cache => cache.has(key))) retiredResources.add(key);
      }
      if (!complete) return;
      let changed = false;
      for (const key of retiredResources) {
        for (const cache of knownResources) if (cache.delete(key)) changed = true;
      }
      retiredResources.clear(); resourceSnapshot = false;
      if (changed) refreshResources();
    } };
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
