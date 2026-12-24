//! Wildlife subscription replacements, independent of unit delta residents.
use super::sight::Sight;
use aoe_core::TileRect;
use aoe_protocol::{AnimalKind, AnimalState, AnimalTask};
use aoe_simulation::GameWorld;

pub(super) fn projectiles(
    world: &GameWorld,
    region: TileRect,
    sight: impl Into<Sight>,
) -> Vec<aoe_protocol::ProjectileState> {
    projectiles_from(world, world.projectiles(), region, sight)
}

/// `projectiles`, choosing from `candidates` (in id order, a superset of
/// those in `region`) rather than from every projectile in flight.
pub(super) fn projectiles_from<'a>(
    world: &GameWorld,
    candidates: impl Iterator<Item = &'a aoe_simulation::Projectile>,
    region: TileRect,
    sight: impl Into<Sight>,
) -> Vec<aoe_protocol::ProjectileState> {
    let sight = sight.into();
    candidates
        .filter(|p| region.contains(p.position(world.tick()).tile_floor()))
        .filter(|p| sight.tile(world, p.position(world.tick()).tile_floor()))
        .map(|p| {
            // Reveal only the visible remainder: endpoints in black/fog must not
            // disclose an unseen firing position or target. A visible firing
            // position keeps the true launch, so the client can pitch the
            // flight along its arc and time the shooter's release.
            let position = p.position(world.tick());
            let visible = |at: aoe_core::WorldPosition| sight.tile(world, at.tile_floor());
            let seen = visible(p.from);
            aoe_protocol::ProjectileState {
                id: p.id,
                attacker: seen.then_some(p.attacker),
                from: if seen { p.from } else { position },
                to: if visible(p.to) { p.to } else { position },
                launched: if seen { p.launched } else { world.tick() },
                impact: p.impact,
                kind: p.native_projectile_id().map_or_else(
                    || match p.kind {
                        aoe_simulation::ProjectileKind::Stone => {
                            aoe_protocol::ProjectileKind::Stone
                        }
                        aoe_simulation::ProjectileKind::Javelin
                        | aoe_simulation::ProjectileKind::Javelins(_) => {
                            aoe_protocol::ProjectileKind::Javelin
                        }
                        aoe_simulation::ProjectileKind::Bolt
                        | aoe_simulation::ProjectileKind::Bolts(_) => {
                            aoe_protocol::ProjectileKind::Bolt
                        }
                        _ => aoe_protocol::ProjectileKind::Arrow,
                    },
                    aoe_protocol::ProjectileKind::Native,
                ),
            }
        })
        .collect()
}

#[path = "wildlife/tests.rs"]
#[cfg(test)]
mod tests;

pub(super) fn animals(
    world: &GameWorld,
    region: TileRect,
    sight: impl Into<Sight>,
) -> Vec<AnimalState> {
    animals_from(world, world.animals(), region, sight)
}

/// `animals`, choosing from `candidates` (in id order: every animal in
/// `region` and every one `player` owns, possibly more).
pub(super) fn animals_from<'a>(
    world: &GameWorld,
    candidates: impl Iterator<Item = &'a aoe_simulation::GameAnimal>,
    region: TileRect,
    sight: impl Into<Sight>,
) -> Vec<AnimalState> {
    let sight = sight.into();
    let own = move |a: &aoe_simulation::GameAnimal| a.owner == Some(sight.player);
    candidates
        .filter(move |a| own(a) || region.contains(a.position.tile_floor()))
        .filter(move |a| own(a) || sight.tile(world, a.position.tile_floor()))
        .map(|a| AnimalState {
            id: a.id,
            kind: match a.kind {
                aoe_simulation::AnimalKind::Sheep => AnimalKind::Sheep,
                aoe_simulation::AnimalKind::Deer => AnimalKind::Deer,
                aoe_simulation::AnimalKind::Boar => AnimalKind::Boar,
                aoe_simulation::AnimalKind::Wolf => AnimalKind::Wolf,
            },
            owner: a.owner,
            hp: a.hp,
            position: a.position,
            task: match a.task {
                aoe_simulation::AnimalTask::Idle => AnimalTask::Idle,
                aoe_simulation::AnimalTask::Fleeing => AnimalTask::Fleeing,
                aoe_simulation::AnimalTask::Attacking => AnimalTask::Attacking,
                aoe_simulation::AnimalTask::Dead => AnimalTask::Dead,
                aoe_simulation::AnimalTask::Carcass => AnimalTask::Carcass,
            },
            food_remaining: a.food_remaining,
            // A chase target belongs to simulation intent; the wire target
            // names an actual attack and is invalid on the walking/Idle pose.
            target: if a.task == aoe_simulation::AnimalTask::Attacking {
                a.target
            } else {
                None
            },
            facing: a.facing as u8,
            moving: a.moving,
            death_tick: a.death_tick,
        })
        .collect()
}
