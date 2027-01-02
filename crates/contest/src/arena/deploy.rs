//! Put the realms of a scene on a fresh cut: civilisation, age, buildings, men and ships.
use super::town::found;
use super::{
    BoxError, Player, Who, campaign,
    controls::Idle,
    ground::{self, Field, Realm},
    minds::League,
    scene::{Goal, Ground, Leader, Men, Place, Scene, SceneAge, Side},
    trial::{Army, Job},
};
use crate::crash::{Crash, Shield};
use crate::draw::{Mix, fill};
use aoe_core::{BridgeSpan, CaptainType, DiplomaticStance, PlayerId, TileCoord, WorldPosition};
use aoe_server::civilisations::Civilisations;
use aoe_simulation::{Age, BuildingKind, GameWorld, UnitKind, civilisation::Catalogue};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// The player who watches, so that every fight is played in full.
pub(super) const WATCHER: PlayerId = PlayerId(9);
/// Joined tiles beyond which ground is no clearing among trees.
const CLEARING: usize = 600;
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
    if scene.united {
        for a in 1..scene.sides.len() as u16 {
            for b in (1..scene.sides.len() as u16).filter(|&b| b != a) {
                world.set_diplomatic_stance(PlayerId(a), PlayerId(b), DiplomaticStance::Ally)?;
            }
        }
    }
    if let Some([from, to]) = field.bridge.filter(|_| scene.ground == Ground::River) {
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
pub(super) fn end(scene: &Scene, role: usize, job: Job) -> usize {
    (role % 2) ^ usize::from(!scene.duel() && job.swapped)
}

/// Soldiers of the realm's own army for about `side.worth`, as its civilisation has them.
pub(super) fn roster(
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
    if side.landing {
        // One boat carries the army, its rams and its Captain.
        let seats = usize::from(world.transport_capacity(player));
        men.truncate(seats.saturating_sub(side.rams + 1));
    }
    men.extend(std::iter::repeat_n(UnitKind::BatteringRam, side.rams));
    men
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
        None if side.led => Some(Who::Today),
        _ => None,
    };
    let mut men = roster(world, player, side, realm, scene);
    let general = leads.is_some() && side.captains > 0;
    if leads.is_some() {
        men.push(UnitKind::Captain);
    }
    // In front of a town, towards the middle of the cut.
    let mut anchor = frame.at(side.army.unwrap_or(side.at), end);
    if !side.buildings.is_empty()
        && side.army.is_none()
        && !side.walls
        && (side.at == Place::Home || side.captains > 0 && side.at == Place::Corner)
        || !side.camp.is_empty()
    {
        let front = if side.captains > 0 { 14 } else { 6 };
        anchor.x += [front, -front][end];
    }
    let mut armies = Vec::new();
    let mut taken = BTreeSet::new();
    let boats = if side.landing {
        // The last boat is the General's.
        campaign::fleet(world, field, player, end, side.captains + 1)?
    } else {
        Vec::new()
    };
    for &(_, beach) in boats.iter().take(side.captains) {
        armies.push(vec![beach; men.len()]);
    }
    let camps = if side.landing {
        Vec::new()
    } else {
        campaign::camps(anchor, end, side.captains)
    };
    let wanted = if side.captains > 0 {
        men.len().max(CLEARING)
    } else {
        men.len()
    };
    for spot in camps {
        let limit = world.config().height_tiles / 2;
        let free = |tile| world.tile_passable(tile) && !taken.contains(&tile);
        // The nearest ground that holds them all, not a clearing among trees.
        let mut places = (0..12)
            .flat_map(|d| [(d, 0), (-d, 0), (0, d), (0, -d), (d, d), (-d, -d)])
            .map(|(x, y)| fill(free, TileCoord::new(spot.x + x, spot.y + y), wanted, limit))
            .find(|places| places.len() == wanted)
            .ok_or_else(|| format!("no ground for an army of {}", men.len()))?;
        places.truncate(men.len());
        taken.extend(places.iter().copied());
        random.shuffle(&mut places);
        armies.push(places);
    }
    let towns: Vec<_> = world
        .buildings()
        .filter(|b| {
            b.player == player
                && (b.kind == BuildingKind::TownCenter
                    || scene.league == League::Generals && b.kind == BuildingKind::Castle)
        })
        .map(|b| (b.id, b.footprint))
        .collect();
    let goal = side.orders.last().map_or(side.at, |order| order.1);
    // The corner itself may be woods or water: the nearest place his men can walk to.
    let mut aside = frame.at(Place::Corner, end);
    if side.borrowed
        && let Some(&start) = armies.iter().flatten().next()
    {
        let size = world.config().width_tiles.max(world.config().height_tiles);
        let away = |t: &TileCoord| (t.x - aside.x).pow(2) + (t.y - aside.y).pow(2);
        let ground = fill(|tile| world.tile_passable(tile), start, usize::MAX, size);
        aside = ground.into_iter().min_by_key(away).unwrap_or(aside);
    }
    let mut army = Army {
        player,
        mind: leads,
        crash: Crash::default(),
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
        aside,
        towns,
        razed: BTreeSet::new(),
        taken: BTreeSet::new(),
        roster: men.clone(),
        boats: Vec::new(),
        sent: None,
        found: BTreeSet::new(),
        successor: false,
        funds: 0,
        started: 0,
    };
    // Each Captain takes the free men around him, so one army is complete before the next.
    let mut captains = Vec::new();
    let mut aboard = Vec::new();
    for places in &armies {
        let mut own = Vec::new();
        for (&kind, &tile) in men.iter().zip(places) {
            own.push(world.spawn_kind(player, kind, WorldPosition::from_tile_center(tile)?)?);
        }
        aboard.push(own.clone());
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
        let all = fill(|t| world.tile_passable(t), anchor, taken.len() + 1, limit);
        let at = (boats.last().map(|(_, beach)| *beach))
            .or_else(|| all.into_iter().find(|&tile| free(tile)))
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
        aboard.push(vec![id]);
    }
    for (men, (boat, _)) in aboard.iter().zip(&boats) {
        world.issue_load(player, men, *boat)?;
    }
    army.boats = boats;
    if side.ships > 0 {
        ships(world, field, scene, side, player)?;
    }
    army.join(world);
    army.started = army.soldiers().count();
    army.funds = super::trial::funds(world, player);
    if let Some(mind) = leads {
        if general {
            world.set_general_mind(player, Shield::new(mind, Who::general, &army.crash));
            // He serves every General alike, so his panic is no General's defeat: he falls silent.
            let captain = Shield::new(scene.captain, Who::captain, &Crash::default());
            world.set_captain_mind(player, captain);
        } else {
            world.set_captain_mind(player, Shield::new(mind, Who::captain, &army.crash));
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
    if matches!(side.goal, Goal::Keep) && army.towns.is_empty() {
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
