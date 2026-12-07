//! The Stewards that run this realm's economy (#1524 W3): the AI sets their
//! intents (resource mix, training) and leaves their villagers to them. It
//! orders a villager itself only when no Steward can take it.
use std::collections::BTreeMap;

use aoe_sdk::{BuildingKind, EntityId, Order, TileCoord, UnitKind};

use super::Done;
use crate::context::Context;
use crate::geometry::dist2;
use crate::view::{Tile, Unit};

/// A seated Steward's domain: its Town Center and how many more villagers
/// it can take.
#[derive(Clone, Debug)]
pub struct Domain {
    pub steward: u32,
    pub center: Tile,
    /// A walkable tile beside the Town Center, where unmanaged villagers go.
    pub door: Tile,
    pub room: usize,
}

/// Every Steward seated in a finished Town Center, in building order.
pub fn domains(ctx: &Context<'_>) -> Vec<Domain> {
    let mut managed: BTreeMap<u32, usize> = BTreeMap::new();
    for villager in &ctx.villagers {
        if let Some(steward) = villager.managed_by {
            *managed.entry(steward).or_default() += 1;
        }
    }
    let cap = usize::from(ctx.config.steward_cap);
    ctx.buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::TownCenter && b.complete)
        .filter_map(|b| {
            let steward = b.garrison.iter().find(|g| g.1 == UnitKind::Steward)?.0;
            let held = managed.get(&steward).copied().unwrap_or(0);
            Some(Domain {
                steward,
                center: b.center(),
                door: (b.x - 1, b.y + b.height),
                room: cap.saturating_sub(held),
            })
        })
        .collect()
}

/// Whether Stewards run this realm's economy: one is seated and manages
/// villagers. Houses, farms and camps are then theirs to build.
pub fn stewards_govern(ctx: &Context<'_>) -> bool {
    ctx.config.defer_to_steward
        && ctx.villagers.iter().any(|v| v.managed_by.is_some())
        && !domains(ctx).is_empty()
}

/// The economy buildings a governing Steward raises and staffs itself.
pub fn steward_builds(kind: BuildingKind) -> bool {
    matches!(
        kind,
        BuildingKind::House
            | BuildingKind::Farm
            | BuildingKind::Mill
            | BuildingKind::LumberCamp
            | BuildingKind::MiningCamp
    )
}

/// What becomes of an unemployed villager no Steward manages.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Care {
    /// A domain with room covers it: its Steward adopts it on a visit.
    Wait,
    /// No domain covers it, one has room: walk it to that Town Center.
    Walk(Tile),
    /// No Steward can take it: the AI gives it a job.
    Ai,
}

/// Decide for one unmanaged villager, taking a place in the domain chosen.
pub fn care(ctx: &mut Context<'_>, domains: &mut [Domain], villager: &Unit) -> Care {
    if !ctx.config.defer_to_steward {
        return Care::Ai;
    }
    let tile = villager.tile();
    let reach = i64::from(ctx.config.steward_domain_tiles).pow(2);
    let Some(index) = (0..domains.len())
        .filter(|i| domains[*i].room > 0)
        .min_by_key(|i| (dist2(domains[*i].center, tile), domains[*i].steward))
    else {
        ctx.board.steward_idle.remove(&villager.id);
        return Care::Ai;
    };
    let domain = &mut domains[index];
    domain.room -= 1;
    if dist2(domain.center, tile) > reach {
        ctx.board.steward_idle.remove(&villager.id);
        return Care::Walk(domain.door);
    }
    let steward = domain.steward;
    let since = match ctx.board.steward_idle.get(&villager.id) {
        Some(&(waited_for, since)) if waited_for == steward => since,
        _ => ctx.tick,
    };
    ctx.board.steward_idle.insert(villager.id, (steward, since));
    let timeout = ctx.config.steward_adopt_seconds * ctx.hz();
    if ctx.tick.saturating_sub(since) < timeout {
        Care::Wait
    } else {
        Care::Ai
    }
}

/// Send an unmanaged villager toward a Steward's Town Center, once a minute
/// at most.
pub fn walk_home(ctx: &mut Context<'_>, villager: &Unit, door: Tile) -> Done {
    let key = format!("home:{}", villager.id);
    if ctx.board.cooling(&key, ctx.tick) {
        return Ok(());
    }
    let order = Order::Move {
        unit: EntityId(villager.id),
        to: TileCoord::new(door.0, door.1),
    };
    ctx.order_or_stop("move", order)?;
    let wait = 60 * ctx.hz();
    ctx.board.cool(&key, ctx.tick, wait);
    ctx.board.bump("walked_to_steward");
    Ok(())
}
