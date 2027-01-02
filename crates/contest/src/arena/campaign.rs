//! What the player does for a General: orders, a landing, and a new General for a fallen one.
//! Everything else is the mind's.
use super::{
    BoxError,
    ground::Field,
    scene::{Goal, Side},
    trial::Army,
};
use crate::draw::fill;
use aoe_core::{
    ArmyState, DiplomaticStance, EntityId, Formation, GeneralOrder, PlayerId, TileCoord, TileRect,
    WorldPosition,
};
use aoe_simulation::{BuildingKind, GameWorld, UnitKind};
use std::collections::BTreeSet;

/// Second in which the boats set the men on the beach.
pub(super) const LANDING: u64 = 5;
/// Tiles at which a new General takes over the Captains he has walked to.
const REACH: i64 = 12;
/// Villagers who repair a town that was taken back.
const CREW: usize = 3;

/// Where the armies of a General gather: up to five beside each other, more behind them.
pub(super) fn camps(anchor: TileCoord, end: usize, captains: usize) -> Vec<TileCoord> {
    let count = captains.max(1);
    (0..count)
        .map(|i| {
            let (row, rows) = (i as i32 % 5, count.min(5) as i32);
            let back = i as i32 / 5 * [-9, 9][end];
            TileCoord::new(anchor.x + back, anchor.y + (2 * row + 1 - rows) * 9 / 2)
        })
        .collect()
}

/// Boats at the shore `end` attacks, each with the beach beside it, and the nearest first.
pub(super) fn fleet(
    world: &mut GameWorld,
    field: &Field,
    player: PlayerId,
    end: usize,
    count: usize,
) -> Result<Vec<(EntityId, TileCoord)>, BoxError> {
    let shore = field.bridge.ok_or("a landing without a sea")?[1 - end];
    let mut boats: Vec<(EntityId, TileCoord)> = Vec::new();
    // A beach below a cliff leads nowhere.
    let limit = world.config().width_tiles;
    let inland = fill(|t| world.tile_passable(t), shore, usize::MAX, limit);
    let inland: BTreeSet<_> = inland.into_iter().collect();
    let ring = |d: i32| {
        (-d..=d)
            .flat_map(move |y| (-d..=d).map(move |x| (x, y)))
            .filter(move |(x, y)| x.abs().max(y.abs()) == d)
    };
    for (x, y) in (0..=16).flat_map(ring) {
        let land = TileCoord::new(shore.x + x, shore.y + y);
        let apart = |(_, other): &(EntityId, TileCoord)| {
            (land.x - other.x).abs().max((land.y - other.y).abs()) >= 3
        };
        if boats.len() == count {
            break;
        }
        if !inland.contains(&land) || !boats.iter().all(apart) {
            continue;
        }
        let boat = [(-1, 0), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .find_map(|(dx, dy)| {
                let at = TileCoord::new(land.x + dx, land.y + dy);
                let at = WorldPosition::from_tile_center(at).ok()?;
                world.spawn_kind(player, UnitKind::TransportShip, at).ok()
            });
        boats.extend(boat.map(|boat| (boat, land)));
    }
    if boats.len() < count {
        return Err(format!("only {} boats reach the shore", boats.len()).into());
    }
    Ok(boats)
}

/// A leader may also have gone over to another realm.
fn serves(world: &GameWorld, army: &Army, id: EntityId) -> bool {
    world
        .unit(id)
        .is_some_and(|u| u.hp > 0 && u.player == army.player)
}

fn distance(a: WorldPosition, b: WorldPosition) -> i64 {
    let (dx, dy) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
    dx * dx + dy * dy
}

/// A realm with towns, as the player who attacks it sees it.
pub(super) struct Rival {
    pub player: PlayerId,
    /// A town of it that is not taken yet.
    pub town: Option<TileRect>,
}

/// Every realm with a town it holds: one of its first towns, else one it has taken.
pub(super) fn rivals(w: &GameWorld, armies: &[Army]) -> Vec<Rival> {
    (armies.iter())
        .map(|army| {
            let taken = armies.iter().filter(|other| other.player != army.player);
            let towns = army.towns.iter().chain(taken.flat_map(|a| &a.towns));
            let held = |id| w.building(id).filter(|b| b.hp > 0).map(|b| b.player);
            Rival {
                player: army.player,
                town: towns
                    .copied()
                    .find(|&(id, _)| held(id) == Some(army.player))
                    .map(|(_, town)| town),
            }
        })
        .collect()
}

/// One second of the player.
pub(super) fn lead(
    world: &mut GameWorld,
    army: &mut Army,
    side: &Side,
    second: u64,
    rivals: &[Rival],
) -> Result<(), BoxError> {
    if second == LANDING {
        for &(boat, beach) in &army.boats {
            world.issue_unload(army.player, boat, beach)?;
        }
    }
    // A mind may have lost them all by then.
    if side.captain_falls == Some(second) {
        let captain = captains(world, army).next();
        if let Some(captain) = captain {
            world.issue_delete(army.player, &[captain])?;
        }
    }
    if army.leader.is_none_or(|id| !serves(world, army, id)) {
        if army.sent.take().is_some() {
            // Else they march on by his last order, and no successor may have them.
            let left: Vec<_> = captains(world, army).collect();
            for captain in left {
                let _ = world.issue_stop(army.player, captain);
            }
        }
        succeed(world, army);
    }
    if side.goal == Goal::Retake {
        rebuild(world, army);
    }
    let Some(general) = army.leader.filter(|&id| serves(world, army, id)) else {
        return Ok(());
    };
    if army.successor && !takes_over(world, army, side, general)? {
        return Ok(());
    }
    let Some(&(at, to)) = army.orders.iter().rev().find(|order| order.0 <= second) else {
        return Ok(());
    };
    let order = if matches!(side.goal, Goal::Take | Goal::Retake) {
        // Against the next realm round the map whose town still stands.
        let seat = |player: PlayerId| [0, 2, 1, 3][usize::from(player.0 % 4)];
        let target = rivals
            .iter()
            .filter_map(|rival| Some((rival.player, rival.town?)))
            .filter(|&(rival, _)| {
                world.diplomatic_stance(army.player, rival) == DiplomaticStance::Enemy
                    && !world.defeated(rival)
            })
            .min_by_key(|&(rival, _)| (seat(rival) + 3 - seat(army.player)) % 4);
        let Some((rival, town)) = target else {
            return Ok(());
        };
        if world.building_visible_to(army.player, town) {
            army.found.insert(rival);
        }
        if army.found.contains(&rival) {
            GeneralOrder::Defeat(rival)
        } else {
            // The player knows where the town lies. By himself a General would search for it.
            GeneralOrder::Move(WorldPosition::from_tile_center(town.min)?)
        }
    } else {
        GeneralOrder::Move(WorldPosition::from_tile_center(to)?)
    };
    if army.sent == Some((at, order)) {
        return Ok(());
    }
    form(world, army, side, general)?;
    world.issue_general_order(army.player, general, order)?;
    army.sent = Some((at, order));
    Ok(())
}

fn captains<'a>(world: &'a GameWorld, army: &'a Army) -> impl Iterator<Item = EntityId> + 'a {
    army.soldiers().filter(|&id| {
        world
            .unit(id)
            .is_some_and(|u| u.hp > 0 && u.player == army.player && u.kind == UnitKind::Captain)
    })
}

/// A taken town below a quarter of its health burns down once the army has left. The player
/// trains a few villagers in each, who repair it.
fn rebuild(world: &mut GameWorld, army: &Army) {
    let damaged = |id: &EntityId| {
        let town = world.building(*id)?;
        let hurt = town.player == army.player && town.hp > 0 && town.hp < town.max_hp;
        hurt.then(|| (*id, town.footprint, town.production_queue.is_empty()))
    };
    let towns: Vec<_> = army.taken.iter().filter_map(damaged).collect();
    for (town, place, idle) in towns {
        let Ok(at) = WorldPosition::from_tile_center(place.min) else {
            continue;
        };
        let crew: Vec<_> = (world.units())
            .filter(|u| u.player == army.player && u.hp > 0 && u.kind == UnitKind::Villager)
            .filter(|u| distance(u.position, at) < (REACH * 1024).pow(2))
            .map(|u| u.id)
            .collect();
        // Refused while the realm is full or the men already work there.
        if idle && crew.len() < CREW {
            let _ = world.issue_train(army.player, town, UnitKind::Villager);
        }
        if !crew.is_empty() {
            let _ = world.issue_construct(army.player, &crew, town);
        }
    }
}

/// Name the number of Captains, so that a Castle replaces a lost one.
fn form(
    world: &mut GameWorld,
    army: &Army,
    side: &Side,
    general: EntityId,
) -> Result<(), BoxError> {
    let gather = world.unit(general).ok_or("no General")?.position;
    let order = GeneralOrder::Form {
        captains: side.captains as u8,
        gather,
    };
    Ok(world.issue_general_order(army.player, general, order)?)
}

/// The player trains one General for a lost one where he has a Castle.
fn succeed(world: &mut GameWorld, army: &mut Army) {
    let next = world
        .units()
        .find(|u| u.player == army.player && u.hp > 0 && u.kind == UnitKind::General)
        .map(|u| u.id);
    if let Some(next) = next {
        army.leader = Some(next);
        army.successor = true;
        return;
    }
    let castle = world
        .buildings()
        .find(|b| b.player == army.player && b.kind == BuildingKind::Castle && b.is_complete())
        .filter(|b| b.production_queue.is_empty())
        .map(|b| b.id);
    if let Some(castle) = castle {
        let _ = world.issue_train(army.player, castle, UnitKind::General);
    }
}

/// A new General walks to the nearest Captain and takes over those around him.
fn takes_over(
    world: &mut GameWorld,
    army: &mut Army,
    side: &Side,
    general: EntityId,
) -> Result<bool, BoxError> {
    let here = world.unit(general).ok_or("no General")?;
    let leads = world.general_status(general).is_some_and(|status| {
        let mut armies = status.armies.iter().flatten();
        armies.any(|a| a.state != ArmyState::Joining)
    });
    if leads {
        army.successor = false;
        return Ok(true);
    }
    let near = captains(world, army)
        .filter_map(|id| Some(world.unit(id)?.position))
        .min_by_key(|&at| distance(here.position, at));
    match near {
        Some(at) if distance(here.position, at) > (REACH * 1024).pow(2) => {
            if !here.moving && !here.planning {
                let _ = world.issue_player_formation_move(
                    army.player,
                    &[general],
                    Formation::Line,
                    at,
                    false,
                    false,
                );
            }
        }
        _ => form(world, army, side, general)?,
    }
    Ok(false)
}
