//! The Stewards that run this realm's economy (#1524 W3): the AI sets their
//! intents (resource mix, training) and leaves their villagers to them. It
//! orders a villager itself only when no Steward can take it.
use aoe_sdk::{BuildingKind, EntityId, Order, TileCoord};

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

/// Every Steward seated in a finished Town Center, from its own report: how
/// many villagers it manages, not a count of the AI's villagers.
pub fn domains(ctx: &Context<'_>) -> Vec<Domain> {
    let cap = ctx.config.steward_cap;
    ctx.buildings
        .iter()
        .filter(|b| b.kind == BuildingKind::TownCenter && b.complete)
        .filter_map(|b| {
            let office = b.steward?;
            let room = if office.full {
                0
            } else {
                usize::from(office.cap.min(cap)).saturating_sub(usize::from(office.managed))
            };
            Some(Domain {
                steward: office.id,
                center: b.center(),
                door: (b.x - 1, b.y + b.height),
                room,
            })
        })
        .collect()
}

/// Whether Stewards run this realm's economy: one reports villagers it
/// manages. Houses, farms and camps are then theirs to build.
pub fn stewards_govern(ctx: &Context<'_>) -> bool {
    ctx.config.defer_to_steward
        && ctx
            .buildings
            .iter()
            .any(|b| b.complete && b.steward.is_some_and(|office| office.managed > 0))
}

/// Every Steward reports its domain full: the realm needs another Town
/// Center (and its Steward) for the villagers to come.
pub fn domains_full(ctx: &Context<'_>) -> bool {
    let mut offices = ctx.buildings.iter().filter_map(|b| b.steward).peekable();
    offices.peek().is_some() && offices.all(|office| office.full)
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
    if ctx
        .board
        .cooling(&format!("homeless:{}", villager.id), ctx.tick)
    {
        return Care::Ai; // no Steward's Town Center is reachable by land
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

/// Seconds a villager no Steward's Town Center can reach is left to the AI.
const HOMELESS_SECONDS: u64 = 300;

/// Send an unmanaged villager toward a Steward's Town Center, once a minute
/// at most.
pub fn walk_home(ctx: &mut Context<'_>, villager: &Unit, door: Tile) -> Done {
    let key = format!("home:{}", villager.id);
    if ctx.board.cooling(&key, ctx.tick) {
        return Ok(());
    }
    // A walk to a door the villager cannot reach is a hopeless route search
    // on the server, every minute: prove the way first.
    match ctx.land_access(villager.tile(), door) {
        Some(true) => {}
        Some(false) => {
            let wait = HOMELESS_SECONDS * ctx.hz();
            ctx.board
                .cool(&format!("homeless:{}", villager.id), ctx.tick, wait);
            ctx.board.bump("walk_unreachable");
            return Ok(());
        }
        None => return Ok(()), // no land query left this decision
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
