//! Who leads an army: a mind, or a computer player's plain orders without any Captain.
use super::{BoxError, scene::Goal, trial::Army};
use aoe_core::{
    DiplomaticStance, EntityId, Formation, GeneralOrder, PlayerId, TileCoord, WorldPosition,
};
use aoe_simulation::{
    CaptainMind, CaptainPlan, CaptainView, EconomyError, GameWorld, GeneralMind, GeneralPlan,
    GeneralView, RecruitView, UnitKind,
};

/// The mind that does nothing. It must lose everywhere.
#[derive(Debug)]
pub(super) struct Idle;

impl GeneralMind for Idle {
    fn command(&self, _: &GeneralView) -> GeneralPlan {
        GeneralPlan::default()
    }
}

impl CaptainMind for Idle {
    fn command(&self, _: &CaptainView) -> CaptainPlan {
        CaptainPlan::default()
    }

    fn recruit(&self, _: &RecruitView) -> Vec<UnitKind> {
        Vec::new()
    }

    fn watches_march(&self) -> bool {
        false
    }
}

/// The player sends his General against the first rival who still stands, or to a place.
pub(super) fn campaign(
    world: &mut GameWorld,
    army: &Army,
    goal: Goal,
    to: TileCoord,
    rivals: &[PlayerId],
) -> Result<(), BoxError> {
    let Some(general) = army
        .leader
        .filter(|&id| world.unit(id).is_some_and(|u| u.hp > 0))
    else {
        return Ok(());
    };
    let rival = rivals.iter().copied().find(|&rival| {
        world.diplomatic_stance(army.player, rival) == DiplomaticStance::Enemy
            && rival != army.player
            && !world.defeated(rival)
    });
    let order = match rival {
        Some(rival) if goal == Goal::Take => GeneralOrder::Defeat(rival),
        _ => GeneralOrder::Move(WorldPosition::from_tile_center(to)?),
    };
    Ok(world.issue_general_order(army.player, general, order)?)
}

/// The player sends the army somewhere: one order to the Captain, or one to all men.
pub(super) fn send(world: &mut GameWorld, army: &Army, to: TileCoord) -> Result<(), BoxError> {
    let to = WorldPosition::from_tile_center(to)?;
    let alive = |id: &EntityId| world.unit(*id).is_some_and(|u| u.hp > 0);
    let ids: Vec<_> = if let Some(leader) = army.leader.filter(alive) {
        vec![leader]
    } else {
        army.soldiers().filter(alive).collect()
    };
    if ids.is_empty() || army.leader.is_some_and(|leader| !alive(&leader)) {
        return Ok(());
    }
    match world.issue_player_formation_move(army.player, &ids, Formation::Line, to, false, true) {
        Ok(()) => Ok(()),
        // Ships have no way to a place on land. They shoot at what comes near.
        Err(_) if army.mind.is_none() => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Each second, every man without a Captain strikes the nearest enemy his realm sees, else the
/// nearest enemy building beside him, else walks on.
pub(super) fn plain(
    world: &mut GameWorld,
    army: &Army,
    to: Option<TileCoord>,
) -> Result<(), BoxError> {
    let near = |a: WorldPosition, b: WorldPosition| {
        let (dx, dy) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
        dx * dx + dy * dy
    };
    let neutral =
        |player| world.diplomatic_stance(army.player, player) != aoe_core::DiplomaticStance::Enemy;
    let seen: Vec<_> = world
        .units()
        .filter(|u| u.hp > 0 && !neutral(u.player) && world.unit_visible_to(army.player, u.id))
        .map(|u| (u.id, u.position))
        .collect();
    let mut sites = Vec::new();
    for b in world.buildings() {
        if !neutral(b.player) && world.building_visible_to(army.player, b.footprint) {
            sites.push((b.id, WorldPosition::from_tile_center(b.footprint.min)?));
        }
    }
    let ids: Vec<_> = army.soldiers().collect();
    for id in ids {
        let Some(u) = world.unit(id).filter(|u| u.hp > 0) else {
            continue;
        };
        let nearest = |from: &[(EntityId, WorldPosition)]| {
            from.iter()
                .copied()
                .min_by_key(|(id, at)| (near(u.position, *at), *id))
        };
        let ram = is_siege(u.kind);
        let foe = nearest(&seen).filter(|_| !ram);
        // Fifteen tiles: what stands between him and where he was sent.
        let site = nearest(&sites).filter(|(_, at)| near(u.position, *at) < (15 * 1024_i64).pow(2));
        let busy = u.moving || u.planning || u.attack_target.is_some();
        if let Some((target, at)) = foe.filter(|_| to.is_some() || !busy) {
            match world.issue_attack(army.player, id, target) {
                Ok(()) => {}
                Err(EconomyError::NoAttackPosition) => {
                    let _ = world.issue_move(id, at);
                }
                // Out of reach behind a wall or across water: he waits.
                Err(_) => {}
            }
        } else if let Some(to) = to.filter(|_| !busy) {
            if let Some((target, _)) = site {
                let _ = world.issue_attack(army.player, id, target);
            } else {
                let _ = world.issue_move(id, WorldPosition::from_tile_center(to)?);
            }
        }
    }
    Ok(())
}

/// Siege goes for the buildings, whoever stands beside it.
pub(super) fn is_siege(kind: UnitKind) -> bool {
    kind.class(kind.default_class()).soldier_role() == Some(3)
}
