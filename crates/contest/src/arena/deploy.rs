//! Put the realms of a scene on a fresh cut: civilisation, age, buildings, men and ships.
use super::{
    BoxError, Player,
    controls::Idle,
    ground::{self, Field, Realm},
    scene::{Goal, Leader, Men, Place, Scene, SceneAge, Side},
    trial::{Army, Job},
};
use crate::draw::{Mix, fill};
use aoe_core::{
    BridgeSpan, CaptainType, DiplomaticStance, PlayerId, TileCoord, TileRect, WorldPosition,
};
use aoe_server::civilisations::Civilisations;
use aoe_simulation::{
    Age, BuildingKind, GameWorld, STAGE_VERSION, StageBuilding, StageList, StagePlayer, Stockpile,
    UnitKind, civilisation::Catalogue,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// Tiles from a town's middle to its wall.
const WALL: i32 = 9;
/// The player who watches, so that every fight is played in full.
pub(super) const WATCHER: PlayerId = PlayerId(9);
const FOOT: &[UnitKind] = &[
    UnitKind::ManAtArms,
    UnitKind::Spearman,
    UnitKind::Archer,
    UnitKind::Militia,
];
const HORSE: &[UnitKind] = &[UnitKind::Knight, UnitKind::LightCavalry];

/// Everybody of `scene` on the empty `world`, which is a fresh cut of `field`.
pub(super) fn armies(
    world: &mut GameWorld,
    field: &Field,
    scene: &Scene,
    job: Job,
    civilisations: Option<&Civilisations>,
) -> Result<Vec<Army>, BoxError> {
    world.set_tick_hz(aoe_server::Config::DEFAULT_SIM_HZ);
    world.set_human_seats(&[WATCHER]);
    world.set_human_views(&[super::trial::view(world)]);
    let mut random = Mix::new(job.seed);
    let realms: Vec<Realm> = scene
        .sides
        .iter()
        .enumerate()
        .map(|(role, side)| realm(scene, side, &field.realms[role % 2], job, civilisations))
        .collect();
    if let Some(civilisations) = civilisations {
        let seats = realms.iter().enumerate();
        let seats = seats.filter_map(|(role, r)| Some((PlayerId(role as u16), r.civilisation?)));
        civilisations.seat(world, seats.collect())?;
    }
    for (role, (side, realm)) in scene.sides.iter().zip(&realms).enumerate() {
        found(world, scene, side, realm, role, job)?;
    }
    for (role, side) in scene.sides.iter().enumerate() {
        for other in 0..scene.sides.len() {
            if side.neutral && other != role {
                let (a, b) = (PlayerId(role as u16), PlayerId(other as u16));
                world.set_diplomatic_stance(a, b, DiplomaticStance::Neutral)?;
                world.set_diplomatic_stance(b, a, DiplomaticStance::Neutral)?;
            }
        }
    }
    if let Some([from, to]) = field.bridge {
        world.place_finished_bridge(BridgeSpan::new(from, to).ok_or("no bridge")?)?;
    }
    if scene.sides.iter().any(|side| side.captains > 0) {
        // An order to defeat somebody needs his acquaintance.
        for a in 0..scene.sides.len() as u16 {
            (0..a).for_each(|b| world.introduce(PlayerId(a), PlayerId(b)));
        }
    }
    (0..scene.sides.len())
        .map(|role| army(world, field, scene, &realms[role], role, job, &mut random))
        .collect()
}

/// What the scene asks of the realm the field drew.
fn realm(
    scene: &Scene,
    side: &Side,
    drawn: &Realm,
    job: Job,
    civilisations: Option<&Civilisations>,
) -> Realm {
    let mut realm = drawn.clone();
    match scene.age {
        Some(SceneAge::Each) => {
            realm.age = [Age::Feudal, Age::Castle, Age::Imperial][job.field % 3];
        }
        Some(SceneAge::One(age)) => realm.age = age,
        None => {}
    }
    if let (Some(Leader::Foot), Some(civilisations)) = (side.leader, civilisations) {
        let foot: Vec<u16> = civilisations
            .names()
            .filter(|(_, name)| {
                matches!(
                    aoe_core::captain(name),
                    Some((CaptainType::Infantry | CaptainType::Archer, _))
                )
            })
            .map(|(id, _)| id)
            .collect();
        if !foot.is_empty() {
            realm.civilisation = Some(foot[job.field % foot.len()]);
        }
    }
    realm
}

/// The end of the cut a role starts from. In a duel the minds change places, else the ends.
fn end(scene: &Scene, role: usize, job: Job) -> usize {
    (role % 2) ^ usize::from(!scene.duel() && job.swapped)
}

fn found(
    world: &mut GameWorld,
    scene: &Scene,
    side: &Side,
    realm: &Realm,
    role: usize,
    job: Job,
) -> Result<(), BoxError> {
    let player = PlayerId(role as u16);
    world.stage_expedition(player, 0);
    let [food, wood, gold, stone] = side.stock;
    let frame = scene.ground.frame();
    let middle = frame.at(side.at, end(scene, role, job));
    let mut buildings = Vec::new();
    let mut used: Vec<TileRect> = Vec::new();
    if side.walls {
        walls(world, player, middle, &mut buildings);
    }
    for &kind in &side.buildings {
        // Half the town stands behind the middle, away from where the men gather.
        let size = (kind.rules().side, kind.rules().depth);
        let spot = (0..=14)
            .flat_map(|ring| {
                (-ring..=ring).flat_map(move |y| (-ring..=ring).map(move |x| (ring, x, y)))
            })
            .filter(|&(ring, x, y): &(i32, i32, i32)| x.abs().max(y.abs()) == ring)
            .map(|(_, x, y)| {
                let min = TileCoord::new(middle.x + x - size.0 / 2, middle.y + y - size.1 / 2);
                TileRect::new(min, TileCoord::new(min.x + size.0, min.y + size.1))
            })
            .find(|rect| {
                let inside = !side.walls
                    || rect.min.x > middle.x - WALL
                        && rect.max.x <= middle.x + WALL
                        && rect.min.y > middle.y - WALL
                        && rect.max.y <= middle.y + WALL;
                // One free tile between two buildings leaves a street.
                let free = used.iter().all(|u| {
                    u.max.x < rect.min.x
                        || rect.max.x < u.min.x
                        || u.max.y < rect.min.y
                        || rect.max.y < u.min.y
                });
                let ground = (rect.min.y..rect.max.y).all(|y| {
                    (rect.min.x..rect.max.x).all(|x| world.tile_passable(TileCoord::new(x, y)))
                });
                inside && free && ground
            })
            .ok_or_else(|| format!("no room for a {kind:?}"))?;
        used.push(spot);
        buildings.push(StageBuilding {
            player,
            kind,
            footprint: spot,
        });
    }
    let asked = buildings.len();
    let laid = world.apply_stage_list(&StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: vec![StagePlayer {
            player,
            age: realm.age,
            stockpile: Stockpile {
                food,
                wood,
                gold,
                stone,
            },
        }],
        buildings,
        units: Vec::new(),
        civilisations: None,
    });
    if laid.buildings_placed != asked {
        return Err(format!("only {} of {asked} buildings stand", laid.buildings_placed).into());
    }
    world.stage_learned(player);
    Ok(())
}

/// A ring of stone with a gate towards each end of the cut. Trees and water close it elsewhere.
fn walls(world: &GameWorld, player: PlayerId, c: TileCoord, buildings: &mut Vec<StageBuilding>) {
    let clear = |rect: TileRect| {
        (rect.min.y..rect.max.y)
            .all(|y| (rect.min.x..rect.max.x).all(|x| world.tile_passable(TileCoord::new(x, y))))
    };
    let gates = [-WALL, WALL].map(|dx| TileRect::from_xywh(c.x + dx, c.y - 2, 1, 4));
    let gates: Vec<_> = gates.into_iter().filter(|&gate| clear(gate)).collect();
    for &footprint in &gates {
        buildings.push(StageBuilding {
            player,
            kind: BuildingKind::StoneGate,
            footprint,
        });
    }
    for (dx, dy) in (-WALL..=WALL).flat_map(|y| (-WALL..=WALL).map(move |x| (x, y))) {
        let tile = TileRect::from_xywh(c.x + dx, c.y + dy, 1, 1);
        if dx.abs().max(dy.abs()) == WALL
            && clear(tile)
            && !gates.iter().any(|g| g.contains(tile.min))
        {
            buildings.push(StageBuilding {
                player,
                kind: BuildingKind::StoneWall,
                footprint: tile,
            });
        }
    }
}

/// Soldiers of the realm's own army for about `side.worth`, as its civilisation has them.
fn roster(
    world: &GameWorld,
    player: PlayerId,
    side: &Side,
    realm: &Realm,
    scene: &Scene,
) -> Vec<UnitKind> {
    let rules = world.civilisation_rules(player);
    let fits = |kind: UnitKind| {
        let horse = matches!(kind.class(kind.default_class()).soldier_role(), Some(2 | 4));
        Catalogue(rules).unit(kind).is_some()
            && ground::price(rules, kind).is_some()
            && (side.men != Some(Men::Horse) || horse)
            && (scene.age.is_none() || kind.required_age() <= realm.age)
    };
    let mut pool: Vec<_> = realm
        .pool
        .iter()
        .copied()
        .filter(|&kind| fits(kind))
        .collect();
    if pool.is_empty() {
        let plain = if side.men == Some(Men::Horse) {
            HORSE
        } else {
            FOOT
        };
        pool = plain.iter().copied().filter(|&kind| fits(kind)).collect();
    }
    let mut left = side.worth;
    let mut men = Vec::new();
    for &kind in pool.iter().cycle().take(400) {
        let price = ground::price(rules, kind).unwrap_or(u32::MAX);
        if left < price / 2 + 1 {
            break;
        }
        left = left.saturating_sub(price);
        men.push(kind);
    }
    men.extend(std::iter::repeat_n(UnitKind::BatteringRam, side.rams));
    men
}

/// Where the armies of a General gather: up to five beside each other, more behind them.
fn camps(anchor: TileCoord, end: usize, captains: usize) -> Vec<TileCoord> {
    let count = captains.max(1);
    (0..count)
        .map(|i| {
            let (row, rows) = (i as i32 % 5, count.min(5) as i32);
            let back = i as i32 / 5 * [-9, 9][end];
            TileCoord::new(anchor.x + back, anchor.y + (2 * row + 1 - rows) * 9 / 2)
        })
        .collect()
}

fn army(
    world: &mut GameWorld,
    field: &Field,
    scene: &Scene,
    realm: &Realm,
    role: usize,
    job: Job,
    random: &mut Mix,
) -> Result<Army, BoxError> {
    let side = &scene.sides[role];
    let player = PlayerId(role as u16);
    let end = end(scene, role, job);
    let frame = scene.ground.frame();
    let leads = match job.minds.get(role) {
        Some(Player::Mind(mind)) => Some(*mind),
        _ => None,
    };
    let mut men = roster(world, player, side, realm, scene);
    let general = leads.is_some() && side.captains > 0;
    if leads.is_some() {
        men.push(UnitKind::Captain);
    }
    // In front of a town, towards the middle of the cut.
    let mut anchor = frame.at(side.army.unwrap_or(side.at), end);
    if !side.buildings.is_empty() && side.army.is_none() && side.at == Place::Home && !side.walls {
        let front = if general { 14 } else { 6 };
        anchor.x += [front, -front][end];
    }
    let mut armies = Vec::new();
    let mut taken = BTreeSet::new();
    for spot in camps(anchor, end, side.captains) {
        let open = (0..12)
            .flat_map(|d| [(d, 0), (-d, 0), (0, d), (0, -d), (d, d), (-d, -d)])
            .map(|(x, y)| TileCoord::new(spot.x + x, spot.y + y))
            .find(|tile| world.tile_passable(*tile) && !taken.contains(tile))
            .ok_or("no ground for an army")?;
        let limit = world.config().height_tiles / 2;
        let free = |tile| world.tile_passable(tile) && !taken.contains(&tile);
        let mut places = fill(free, open, men.len(), limit);
        if places.len() < men.len() {
            return Err(format!("room for {} of {} men", places.len(), men.len()).into());
        }
        taken.extend(places.iter().copied());
        random.shuffle(&mut places);
        armies.push(places);
    }
    let town = world
        .buildings()
        .find(|b| b.player == player && b.kind == BuildingKind::TownCenter)
        .map(|b| b.id);
    let goal = side.orders.last().map_or(side.at, |order| order.1);
    let mut army = Army {
        player,
        mind: leads,
        leader: None,
        men: BTreeMap::new(),
        lost_buildings: world
            .buildings()
            .filter(|b| b.player == player)
            .map(|b| (b.id, b.hp))
            .collect(),
        goal: frame.at(goal, end),
        orders: side
            .orders
            .iter()
            .map(|&(second, to)| (second, frame.at(to, end)))
            .collect(),
        aside: frame.at(Place::Corner, end),
        town,
        funds: 0,
        started: 0,
    };
    // Each Captain takes the free men around him, so one army is complete before the next.
    let mut captains = Vec::new();
    for places in &armies {
        let mut own = Vec::new();
        for (&kind, &tile) in men.iter().zip(places) {
            own.push(world.spawn_kind(player, kind, WorldPosition::from_tile_center(tile)?)?);
        }
        if leads.is_some()
            && let Some(captain) = own.pop()
        {
            if own
                .iter()
                .any(|&id| world.captain_controller(id) != Some(captain))
            {
                return Err("uncommanded soldier at start".into());
            }
            captains.push(captain);
        }
    }
    army.leader = captains.first().copied();
    if general {
        let free = |tile| world.tile_passable(tile) && !taken.contains(&tile);
        let limit = world.config().height_tiles / 2;
        let all = fill(|t| world.tile_passable(t), anchor, usize::MAX, limit);
        let at = all
            .into_iter()
            .find(|&tile| free(tile))
            .ok_or("no ground for a General")?;
        let id = world.spawn_kind(
            player,
            UnitKind::General,
            WorldPosition::from_tile_center(at)?,
        )?;
        if captains.iter().any(|&c| world.general_of(c) != Some(id)) {
            return Err("a Captain without his General at start".into());
        }
        army.leader = Some(id);
    }
    if side.ships > 0 {
        ships(world, field, scene, side, player)?;
    }
    army.join(world);
    army.started = army.soldiers().count();
    army.funds = super::trial::funds(world, player);
    if let Some(mind) = leads {
        if general {
            world.set_general_mind(player, mind.general());
            world.set_captain_mind(player, scene.captain.captain());
        } else {
            world.set_captain_mind(player, mind.captain());
        }
        if side.train {
            for captain in captains {
                world.issue_captain_training(player, captain, true)?;
            }
        }
    } else {
        // No Captain may be won or trained here, but if one is, he leads nobody.
        world.set_captain_mind(player, Arc::new(Idle));
    }
    if matches!(side.goal, Goal::Keep) && town.is_none() {
        return Err("no town to keep".into());
    }
    Ok(army)
}

/// Warships on the water beside the bridge.
fn ships(
    world: &mut GameWorld,
    field: &Field,
    scene: &Scene,
    side: &Side,
    player: PlayerId,
) -> Result<(), BoxError> {
    let middle = scene.ground.frame().at(Place::Centre, 0);
    let banks = field.bridge.ok_or("ships without a river")?;
    let wet = {
        let map = ground::source(world)?;
        fill(
            |tile| {
                tile.y != banks[0].y
                    && (tile.y - middle.y).abs() < 9
                    && ground::water(map, tile) == Some(true)
                    || tile == middle
            },
            middle,
            200,
            12,
        )
    };
    let mut afloat = 0;
    // The farthest first, and room between two hulls.
    for tile in wet.into_iter().rev().step_by(3) {
        if afloat == side.ships {
            break;
        }
        let at = WorldPosition::from_tile_center(tile)?;
        afloat += usize::from(world.spawn_kind(player, UnitKind::Galley, at).is_ok());
    }
    if afloat < side.ships {
        return Err(format!("only {afloat} ships float").into());
    }
    Ok(())
}
