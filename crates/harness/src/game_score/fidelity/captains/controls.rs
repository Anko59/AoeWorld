//! Who commands each side: today's mind, a candidate, or a calibration opponent that keeps the
//! same officer on the field with no autonomous command.
use super::{BoxError, CANDIDATES, Mind, trial::Army};
use aoe_core::{CombatStance, Formation, WorldPosition};
use aoe_simulation::GameWorld;

pub(super) fn take_over(world: &mut GameWorld, army: &Army) -> Result<(), BoxError> {
    if let Mind::Candidate(i) = army.mind {
        world.set_captain_mind(army.player, (CANDIDATES[i].1)());
    }
    if matches!(army.mind, Mind::Still | Mind::Nearest) {
        world.stage_without_command(army.leader);
        if army.mind == Mind::Still {
            let armed: Vec<_> = army
                .ids
                .iter()
                .copied()
                .filter(|&id| world.unit(id).is_some_and(|u| armed(u.kind)))
                .collect();
            world.issue_stance(army.player, &armed, CombatStance::NoAttack)?;
        }
    }
    Ok(())
}

pub(super) fn order(
    world: &mut GameWorld,
    army: &Army,
    to: WorldPosition,
    change: bool,
    manual: Option<aoe_core::EntityId>,
) -> Result<(), BoxError> {
    if army.mind == Mind::Still {
        return Ok(());
    }
    let living: Vec<_> = army
        .ids
        .iter()
        .copied()
        .filter(|&id| Some(id) != manual && world.unit(id).is_some_and(|u| u.hp > 0))
        .collect();
    if living.is_empty() {
        return Ok(());
    }
    if change {
        world.issue_player_formation_move(
            army.player,
            &living,
            Formation::Line,
            to,
            false,
            true,
        )?;
        return Ok(());
    }
    if army.mind == Mind::Nearest {
        let seen: Vec<_> = world
            .units()
            .filter(|u| {
                u.player != army.player && u.hp > 0 && world.unit_visible_to(army.player, u.id)
            })
            .collect();
        for id in living {
            let u = world.unit(id).ok_or("missing living soldier")?;
            let nearest = seen.iter().min_by_key(|v| {
                let dx = i64::from(u.position.x - v.position.x);
                let dy = i64::from(u.position.y - v.position.y);
                (dx * dx + dy * dy, v.id)
            });
            if let Some(target) = nearest {
                if armed(u.kind) {
                    match world.issue_attack(army.player, id, target.id) {
                        Ok(()) => {}
                        Err(aoe_simulation::EconomyError::NoAttackPosition) => {
                            world.issue_move(id, target.position)?;
                        }
                        Err(error) => return Err(error.into()),
                    }
                } else {
                    world.issue_move(id, target.position)?;
                }
            } else if !u.moving && !u.planning && u.attack_target.is_none() {
                world.issue_move(id, to)?;
            }
        }
    }
    Ok(())
}
fn armed(kind: aoe_simulation::UnitKind) -> bool {
    aoe_simulation::civilisation::Catalogue(None)
        .unit(kind)
        .is_some_and(|r| r.combat.attack > 0)
}
