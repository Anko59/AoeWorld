// Every symbol of the far view: which layers there are, what they count, how
// they are drawn and what a click on them hits.
import { drawTethers, initBoard } from '/navigation/landscape/layout/board.js';
import { createLane, FOE, REACH, SEEN } from '/navigation/landscape/layout/group.js';
import { createStamps } from '/navigation/landscape/layout/stamps.js';
import { baseBox, baseItems, baseRule, nameBases } from '/navigation/landscape/bases.js';
import { drawFight, fightBadge, fightRule, findFights, NEAR } from '/navigation/landscape/fights.js';
import { initUnits, lastSeen, leadShare, unitRule } from '/navigation/landscape/groups.js';
import { drawResource, initResources, resourceArt, resourceBox, resourceRule } from '/navigation/landscape/resources.js';
import { armyBox, drawArmy, drawWorkers, homeIndex, nameArmies, workerBox } from '/navigation/landscape/units.js';
import { managerBox, managerRule } from '/navigation/tokens.js';
import { kindSprite } from '/interface/ui-art.js';
import { unitKind } from '/interface/menu/catalog.js';

const portrait = kind => kindSprite(unitKind(kind));

export function initSymbols({ fog, actors, settlements, tokens, contacts, standing, land, realms, changed }) {
  const units = initUnits(owner => land().get(owner)?.hostile === false ? 1 : 0);
  const resources = initResources(fog, changed), board = initBoard(), stamps = createStamps();
  const lanes = {
    bases: createLane(REACH.base, baseRule), fights: createLane(REACH.fight, fightRule),
    armies: createLane(REACH.army, { ...unitRule, size: group => armyBox(group).half * 2 }),
    managers: createLane(REACH.manager, managerRule),
    workers: createLane(REACH.worker, unitRule), resources: createLane(REACH.resource, resourceRule),
  };
  // The men lost in the fog, as of the same moment as the men in sight.
  let lost = [], sightings, picks = [], represented = 0;
  // All that a bubble shows: the men of each owner and the unit on its face.
  function bubble(group) {
    const lead = leadShare(group);
    return [group.side, group.count, group.fighting > 0, lead.owner, stamps.art(lead.kind >= 0 ? portrait(lead.kind) : null),
      ...group.shares.map(share => `${share.owner}:${share.count}:${share.colour}`)].join();
  }
  // Most important first: who is placed first keeps its place on the ground.
  function layers({ level, unit, tiered, options }) {
    const markers = level === 1;
    return [
      tiered && options.buildings && { name: 'bases', version: `${settlements.version},${markers}`,
        source: () => baseItems(settlements.places(), markers), box: baseBox },
      options.armies && { name: 'fights', version: `${units.version},${standing.revision}`,
        source: () => findFights(units.brawlers(NEAR), standing.teamOf), box: group => fightBadge(group).box },
      (options.armies || options.threats) && { name: 'armies', version: `${units.version},${options.armies},${options.threats}`,
        source(near, add) {
          if (options.armies) units.soldiers(near, add);
          if (options.threats) return lost;
        }, box: armyBox },
      { name: 'managers', version: `${tokens.version},${options.armies},${options.economy}`,
        source: () => tokens.managers(options), box: managerBox },
      options.economy && { name: 'workers', version: units.version, source: units.workers, box: workerBox },
      options.resources && { name: 'resources', version: resources.version, source: (near, add) => resources.visit(unit, near, add), box: resourceBox },
    ].filter(Boolean).map(layer => ({ ...layer, lane: lanes[layer.name] }));
  }
  return {
    // True when the counts behind the symbols moved, so the view must be drawn.
    refresh(revision, now, options, worldWidth, worldHeight) {
      resources.world(worldWidth, worldHeight);
      const counted = options.resources && resources.refresh(now);
      const seen = contacts.revision(), next = `${revision},${seen}`;
      // The list of the last seen is written at each draw: when it changed, all are
      // counted at once, so that one draw shows it with the men it belongs to.
      const moved = (options.armies || options.economy || options.threats) && units.ready(next, now)
        || options.threats && seen !== sightings;
      if (moved) {
        sightings = seen;
        units.update(actors.records(), next, now);
        lost = lastSeen(contacts.seen());
      }
      return counted || moved;
    },
    restage: units.restage, forces: units.forces,
    // `context` is in CSS px. `blocks` are buildings that are already drawn.
    draw(context, state, scale, view, blocks, space, canvas) {
      const seen = board.layout(layers(state), view, blocks);
      const of = Object.fromEntries(Object.keys(lanes).map(name => [name, seen.filter(symbol => symbol.layer === name)]));
      drawTethers(context, seen);
      stamps.begin(context);
      for (const symbol of of.resources) {
        const { side, count } = symbol.group;
        stamps.draw(context, `resource ${side},${count},${stamps.art(resourceArt(symbol.group))}`, symbol, drawResource);
      }
      for (const symbol of of.workers) {
        stamps.draw(context, `workers ${bubble(symbol.group)}`, symbol, (to, at) => drawWorkers(to, at, portrait));
      }
      const places = settlements.bases(context, of.bases, scale);
      const raided = homeIndex(settlements.homes());
      for (const symbol of [...of.armies].reverse()) {
        symbol.threat = symbol.group.side === FOE && raided(symbol.group);
        stamps.draw(context, `army ${symbol.threat},${bubble(symbol.group)}`, symbol, (to, at) => drawArmy(to, at, portrait, symbol.threat));
      }
      for (const symbol of of.fights) drawFight(context, symbol);
      tokens.draw(context, of.managers, scale, portrait);
      for (const { layer, x, y, box } of seen) space.take(x - box.half, y - box.above, x + box.half, y + box.below, -2, layer);
      represented = 0;
      picks = [...of.workers, ...of.armies, ...of.managers.filter(({ group }) => group.members.length > 1)].map(symbol => {
        const { layer, group, x, y, box, threat } = symbol, count = group.count ?? group.members.length;
        if (group.shares && group.side !== SEEN) represented += count;
        return { layer, x, y, r: Math.min(box.half, box.above), count, side: group.side, threat: !!threat,
          kind: group.shares ? leadShare(group).kind : -1, world: [group.x, group.y] };
      });
      canvas.dataset.picks = JSON.stringify(picks);
      canvas.dataset.clusters = String(picks.length);
      canvas.dataset.fights = String(of.fights.length);
      canvas.dataset.forests = String(of.resources.filter(({ group }) => group.side === 1).length);
      canvas.dataset.fishingGrounds = String(of.resources.filter(({ group }) => group.side === 4).length);
      canvas.dataset.resources = String(resources.size);
      canvas.dataset.symbols = JSON.stringify(seen.map(({ layer, group, x, y, box }) => ({ layer, lane: group.side, x, y, ...box,
        count: group.count ?? group.places ?? group.members.length })));
      return { ...places, of };
    },
    // Names go last, where symbols and menus leave room.
    // On the whole world the land carries the realm names instead of the towns.
    names(context, { bases, armies }, space, continent) {
      if (!continent) nameBases(context, bases, space, realms());
      return nameArmies(context, armies, space, realms());
    },
    // The ground a click at (x, y), CSS px, points at: a direct hit, or the
    // nearest symbol within a finger's reach.
    pick(x, y) {
      let nearest = null, distance = Infinity;
      for (const symbol of picks) {
        const dx = Math.abs(x - symbol.x), dy = Math.abs(y - symbol.y), next = Math.hypot(dx, dy);
        if (next <= symbol.r) return symbol.world;
        if (next < distance && dx <= 22 && dy <= 22) { nearest = symbol.world; distance = next; }
      }
      return nearest;
    },
    clear() { picks = []; },
    get represented() { return represented; },
    resources,
    release() {
      units.release(); board.reset(); stamps.clear(); lost = []; picks = [];
      for (const lane of Object.values(lanes)) lane.reset();
    },
    reset() { this.release(); units.reset(); resources.reset(); },
  };
}
