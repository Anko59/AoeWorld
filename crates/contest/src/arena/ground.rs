//! Draw terrain, realms and their soldiers from one public computer game.
use super::{
    BoxError,
    scene::{Ground, Place},
};
use crate::draw::{Mix, fill};
use aoe_core::{BridgeSpan, PlayerId, Seed, TileCoord, TileRect};
use aoe_map::{MapChunkGenerator, WaterKind};
use aoe_server::{HeadlessMatch, civilisations::Civilisations};
use aoe_simulation::{
    Age, GameWorld, StageList, Terrain, UnitKind,
    civilisation::{Catalogue, CivilisationRules},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    ops::Range,
    path::Path,
};

/// Clearance in half tiles: a gap is at most this wide, open ground at least that.
const NARROW: u8 = 5;
const WIDE: u8 = 10;
/// Tiles from shore to shore.
const SEA: Range<i32> = 14..64;
/// The ground around both ends, where the armies stand, is not on the way.
const ENDS: i32 = 10;
/// Soldiers of a realm that can lend its army to a scene.
const ARMY: usize = 6;
const POOL: usize = 80;
const TRIES: u64 = 60_000;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Realm {
    pub civilisation: Option<u16>,
    pub age: Age,
    /// Its soldiers in the order they join a scene.
    pub pool: Vec<UnitKind>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Field {
    pub rect: TileRect,
    pub realms: [Realm; 2],
    pub bridge: Option<[TileCoord; 2]>,
}

pub(super) type Fields = BTreeMap<Ground, Vec<Field>>;

/// What the nightly game stored of one of its stages.
#[derive(serde::Deserialize)]
pub(super) struct Stage {
    #[serde(default)]
    ai_game: bool,
    pub place: String,
    pub stage: String,
    pub package_hash: String,
    /// A ranked arena: its positions count from this corner of the map.
    cut: Option<TileRect>,
    tick: u64,
    list: StageList,
    /// Names this game, and so its land, among those of other nights.
    #[serde(skip)]
    pub night: String,
}

pub(super) fn load() -> Result<(Stage, GameWorld), BoxError> {
    let path = Path::new(".cache/benchmark/stages/middle.json");
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut stage: Stage = serde_json::from_slice(&bytes)?;
    stage.night = crate::fingerprint::of([bytes.as_slice()]);
    if !stage.ai_game {
        return Err("only a public AI game can supply a contest".into());
    }
    let world = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?
        .block_on(HeadlessMatch::bare_region(
            Path::new(".cache/benchmark/map"),
            &stage.package_hash,
            None,
        ))?;
    Ok((stage, world))
}

pub(super) fn source(world: &GameWorld) -> Result<&MapChunkGenerator, BoxError> {
    match world.terrain() {
        Terrain::Map { generator, .. } => Ok(generator),
        Terrain::Uniform(_) => Err("missing real ground".into()),
    }
}

pub(super) fn price(rules: Option<&CivilisationRules>, kind: UnitKind) -> Option<u32> {
    let cost = Catalogue(rules).unit(kind)?.combat.training?.cost;
    Some(cost.food + cost.wood + cost.stone + cost.gold).filter(|&sum| sum > 0)
}

pub(super) fn fights_on_land(kind: UnitKind) -> bool {
    matches!(
        kind.class(kind.default_class()).soldier_role(),
        Some(0..=2 | 4)
    ) && !kind.is_naval()
}

pub(super) fn places(world: &GameWorld, anchor: TileCoord, n: usize) -> Vec<TileCoord> {
    let limit = world.config().height_tiles / 2;
    fill(|tile| world.tile_passable(tile), anchor, n, limit)
}

/// The narrowest place of the widest way between both ends, in half tiles.
fn gap(world: &GameWorld, bounds: TileRect, ends: [TileCoord; 2]) -> Option<u8> {
    let near = |a: TileCoord, b: TileCoord| (a.x - b.x).abs().max((a.y - b.y).abs()) <= ENDS;
    let clear = |tile| world.static_clearance(UnitKind::ManAtArms, tile).min(WIDE);
    (1..=WIDE).rev().find(|&width| {
        let open = |tile: TileCoord| {
            bounds.contains(tile)
                // A man who starts among trees must still get out of them.
                && clear(tile) >= if near(tile, ends[0]) || near(tile, ends[1]) { width.min(3) } else { width }
        };
        fill(open, ends[0], usize::MAX, bounds.max.x).contains(&ends[1])
    })
}

/// The banks of the water in the middle, joined to their ends: of a river for a bridge straight
/// across, or of a sea.
fn bridge(world: &GameWorld, ground: Ground) -> Option<[TileCoord; 2]> {
    let frame = ground.frame();
    let centre = frame.at(Place::Centre, 0);
    let wet = |tile| water(source(world).ok()?, tile);
    let widest = if ground == Ground::Strait {
        SEA.end
    } else {
        14
    };
    let bank = |step: i32| {
        (1..widest)
            .map(|n| TileCoord::new(centre.x + n * step, centre.y))
            .find(|&tile| wet(tile) == Some(false))
    };
    let banks = [bank(-1)?, bank(1)?];
    if ground == Ground::Strait {
        SEA.contains(&(banks[1].x - banks[0].x)).then_some(())?;
    } else {
        BridgeSpan::new(banks[0], banks[1])?;
    }
    let joined = [0, 1].into_iter().all(|end| {
        let start = frame.at(Place::Home, end);
        fill(|t| world.tile_passable(t), start, usize::MAX, frame.size.x).contains(&banks[end])
    });
    joined.then_some(banks)
}

pub(super) fn water(source: &MapChunkGenerator, tile: TileCoord) -> Option<bool> {
    Some(source.tile_at(tile)?.water != WaterKind::None)
}

/// The middle of a sea of a fitting width between two shores west and east of `tile`.
fn midway(map: &MapChunkGenerator, tile: TileCoord) -> Option<TileCoord> {
    let shore = |step: i32| {
        (1..SEA.end)
            .map(|n| tile.x + n * step)
            .find(|&x| water(map, TileCoord::new(x, tile.y)) == Some(false))
    };
    let (west, east) = (shore(-1)?, shore(1)?);
    SEA.contains(&(east - west))
        .then(|| TileCoord::new(west.midpoint(east), tile.y))
}

/// The places of towns on this ground.
fn towns(ground: Ground) -> Vec<TileCoord> {
    let places: &[Place] = match ground {
        Ground::Square => &[Place::Home, Place::Corner],
        _ => &[Place::Home],
    };
    let at = |&place| [0, 1].map(|end| ground.frame().at(place, end));
    places.iter().flat_map(at).collect()
}

/// A look at the map for water under a town, before the land is cut out and read.
fn dry(map: &MapChunkGenerator, ground: Ground, min: TileCoord) -> bool {
    towns(ground).iter().all(|town| {
        let probe = |d: i32| {
            let (x, y) = (d % 5 * 5 - 10, d / 5 * 5 - 10);
            TileCoord::new(min.x + town.x + x, min.y + town.y + y)
        };
        (0..25).all(|d| water(map, probe(d)) == Some(false))
    })
}

/// Whether the cut serves as `ground`, and with which bridge.
fn inspect(world: &GameWorld, ground: Ground) -> Option<Option<[TileCoord; 2]>> {
    let frame = ground.frame();
    let ends = [0, 1].map(|end| frame.at(Place::Home, end));
    let room = |tile, n: usize| {
        world.static_clearance(UnitKind::ManAtArms, tile) >= 3 && places(world, tile, n).len() == n
    };
    if !ends.iter().all(|&end| room(end, 40)) {
        return None;
    }
    if ground == Ground::River {
        return bridge(world, ground).map(Some);
    }
    let others = [Place::Centre, Place::Flank].map(|place| frame.at(place, 0));
    if ground != Ground::Strait && !others.iter().all(|&tile| room(tile, 20)) {
        return None;
    }
    if matches!(
        ground,
        Ground::Land | Ground::Front | Ground::Strait | Ground::Square
    ) {
        // A town with its walls needs its ground nearly whole, a small one only most of it.
        let enough = match ground {
            Ground::Strait | Ground::Square => 330,
            _ => 400,
        };
        let whole = towns(ground).iter().all(|end| {
            let free = |d: i32| {
                world.tile_passable(TileCoord::new(end.x + d % 21 - 10, end.y + d / 21 - 10))
            };
            (0..441).filter(|&d| free(d)).count() >= enough
        });
        if !whole {
            return None;
        }
    }
    if ground == Ground::Strait {
        return bridge(world, ground).map(Some);
    }
    let gap = gap(world, frame.bounds(), ends)?;
    if ground == Ground::Square {
        let corners = [0, 1].map(|end| frame.at(Place::Corner, end));
        let joined = [[ends[0], corners[0]], [ends[0], corners[1]]]
            .into_iter()
            .all(|pair| self::gap(world, frame.bounds(), pair).is_some_and(|gap| gap > NARROW));
        return (joined && gap > NARROW).then_some(None);
    }
    match ground {
        Ground::Passage | Ground::Road => gap <= NARROW,
        // Several armies need no open plain, only a way that is no passage.
        Ground::Front => gap > NARROW,
        _ => gap >= WIDE,
    }
    .then_some(None)
}

/// The realms of the game that have an army, with the civilisation the game names.
fn realms(stage: &Stage, ids: &[u16], random: &mut Mix) -> Vec<Realm> {
    let mut armies: BTreeMap<PlayerId, Vec<UnitKind>> = BTreeMap::new();
    for unit in &stage.list.units {
        if fights_on_land(unit.kind) {
            armies.entry(unit.player).or_default().push(unit.kind);
        }
    }
    let refs = stage.list.civilisations.as_ref();
    let known: BTreeMap<_, _> =
        refs.map_or_else(BTreeMap::new, |r| r.seats.iter().copied().collect());
    let ages: BTreeMap<_, _> = stage
        .list
        .players
        .iter()
        .map(|p| (p.player, p.age))
        .collect();
    armies
        .into_iter()
        .filter(|(_, army)| army.len() >= ARMY)
        .map(|(player, mut army)| {
            random.shuffle(&mut army);
            let own = known.get(&player).copied().filter(|id| ids.contains(id));
            Realm {
                civilisation: own,
                age: ages
                    .get(&player)
                    .copied()
                    .unwrap_or(Age::Castle)
                    .max(Age::Feudal),
                pool: army.iter().copied().cycle().take(POOL).collect(),
            }
        })
        .collect()
}

pub(super) fn draw(
    stage: &Stage,
    world: &GameWorld,
    civilisations: Option<&Civilisations>,
    grounds: &BTreeSet<Ground>,
    count: usize,
    holds: impl Fn(&GameWorld, Ground, &Field, usize) -> Result<(), BoxError>,
) -> Result<Fields, BoxError> {
    let mut random = Mix::new(stage.tick);
    let ids: Vec<u16> =
        civilisations.map_or_else(Vec::new, |c| c.names().map(|(id, _)| id).collect());
    let realms = realms(stage, &ids, &mut random);
    if realms.is_empty() {
        return Err("no realm with an army in this stage".into());
    }
    let troops: Vec<_> = stage
        .list
        .units
        .iter()
        .filter(|u| fights_on_land(u.kind))
        .collect();
    let map = source(world)?;
    let side = world.config().width_tiles;
    let corner = stage.cut.map_or(TileCoord::new(0, 0), |cut| cut.min);
    let mut fields = Fields::new();
    let mut taken: Vec<TileRect> = Vec::new();
    for &ground in grounds {
        let found = fields.entry(ground).or_default();
        let size = ground.frame().size;
        let mut refused = String::new();
        for attempt in 0..TRIES {
            if found.len() == count {
                break;
            }
            // Near the realms first. A river may be far from every army.
            let near = troops[random.below(troops.len())].position.tile_floor();
            let near = TileCoord::new(near.x + corner.x, near.y + corner.y);
            let (x, y) = if attempt % 2 == 0 {
                let mut around = |at: i32| at + random.below(257) as i32 - 128;
                (around(near.x), around(near.y))
            } else {
                (
                    random.below(side as usize) as i32,
                    random.below(side as usize) as i32,
                )
            };
            let middle = TileCoord::new(x, y);
            let centred = match ground {
                Ground::Strait => midway(map, middle),
                _ => Some(middle),
            };
            let Some(TileCoord { x, y }) = centred else {
                continue;
            };
            let min = TileCoord::new(x - size.x / 2, y - size.y / 2);
            let rect = TileRect::new(min, TileCoord::new(min.x + size.x, min.y + size.y));
            let apart = |f: &TileRect| {
                f.max.x <= rect.min.x
                    || rect.max.x <= f.min.x
                    || f.max.y <= rect.min.y
                    || rect.max.y <= f.min.y
            };
            if min.x < 0
                || min.y < 0
                || rect.max.x > side
                || rect.max.y > side
                || !taken.iter().all(apart)
            {
                continue;
            }
            let wet = |dx: i32| water(map, TileCoord::new(x + dx, y));
            if wet(0) != Some(matches!(ground, Ground::River | Ground::Strait))
                || wet(-size.x / 3) != Some(false)
                || wet(size.x / 3) != Some(false)
                || matches!(ground, Ground::Strait | Ground::Square) && !dry(map, ground, min)
            {
                continue;
            }
            let cut = GameWorld::from_generator_cut(map, rect, Seed(attempt))?;
            let Some(bridge) = inspect(&cut, ground) else {
                continue;
            };
            let first = random.below(realms.len());
            // A realm meets another where there is one.
            let second = (first + 1 + random.below(realms.len().saturating_sub(1))) % realms.len();
            let field = Field {
                rect,
                realms: [first, second].map(|i| {
                    let mut realm = realms[i].clone();
                    // A game of the general civilisation still gives its land and armies.
                    if realm.civilisation.is_none() && !ids.is_empty() {
                        realm.civilisation = Some(ids[random.below(ids.len())]);
                    }
                    realm
                }),
                bridge,
            };
            if let Err(why) = holds(&cut, ground, &field, found.len()) {
                refused = format!("{why}");
                continue;
            }
            taken.push(rect);
            found.push(field);
        }
        if found.len() < count {
            let found = found.len();
            return Err(format!("found only {found} cuts of {ground:?} ground; {refused}").into());
        }
    }
    Ok(fields)
}
