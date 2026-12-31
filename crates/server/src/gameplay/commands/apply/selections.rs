use super::*;
use aoe_core::PlayerId;
use aoe_simulation::{EconomyError, GameWorld, TileVisibility, UnitKind};

/// A player's order takes a Ranger's scouts and Spies out of the crew.
/// Grouped orders name their units through their members.
pub(super) fn ordered_units(action: &PendingAction) -> Vec<EntityId> {
    match action {
        PendingAction::Stance { unit_ids, .. }
        | PendingAction::Formation { unit_ids, .. }
        | PendingAction::Load { unit_ids, .. }
        | PendingAction::Hunt { unit_ids, .. } => unit_ids.clone(),
        PendingAction::MoveSelection(order) => order.unit_ids.clone(),
        PendingAction::StopSelection(ids) | PendingAction::PatrolSelection(ids, _) => ids.clone(),
        PendingAction::AttackSelection { entity_ids, .. } => entity_ids.clone(),
        PendingAction::Attack { entity_id, .. }
        | PendingAction::AutoScout { entity_id, .. }
        | PendingAction::Gather { entity_id, .. }
        | PendingAction::Move { entity_id, .. }
        | PendingAction::Stop { entity_id }
        | PendingAction::Garrison { entity_id, .. }
        | PendingAction::DropOff { entity_id, .. }
        | PendingAction::Patrol(entity_id, _) => vec![*entity_id],
        _ => Vec::new(),
    }
}

pub(super) fn attack_selection(
    world: &mut GameWorld,
    player: PlayerId,
    ids: &[EntityId],
    target: EntityId,
) -> Result<(), EconomyError> {
    let visible = world.unit_visible_to(player, target)
        || world.animal(target).is_some_and(|animal| {
            animal.owner == Some(player)
                || world.visibility(player, animal.position.tile_floor()) == TileVisibility::Visible
        })
        || world.building_entity_visible_to(player, target);
    if !visible {
        return Err(EconomyError::InvalidTarget);
    }
    world.issue_player_attack(player, ids, target)
}

/// Retain the first refusal when every member fails. Partial successes apply
/// in selection order and, like Stop, acknowledge the player action once.
pub(super) fn apply_each(
    world: &mut GameWorld,
    player: PlayerId,
    actions: impl Iterator<Item = PendingAction>,
) -> CommandResult {
    let mut aggregate = None;
    for action in actions {
        let result = apply(world, player, action);
        if aggregate.is_none() || result == CommandResult::Accepted {
            aggregate = Some(result);
        }
    }
    aggregate.unwrap_or(CommandResult::RejectedUnknownEntity)
}

pub(super) fn move_selection(
    world: &mut GameWorld,
    player: PlayerId,
    order: SelectionMove,
) -> CommandResult {
    let SelectionMove {
        unit_ids,
        formation,
        destination,
        queued,
        attack_move,
    } = order;
    let (mut formed, mut scalar): (Vec<_>, Vec<_>) = unit_ids.into_iter().partition(|&id| {
        world.unit(id).is_some_and(|u| {
            u.player == player
                && u.hp > 0
                && !u.kind.is_naval()
                && !matches!(
                    u.kind,
                    UnitKind::Villager | UnitKind::Steward | UnitKind::Vassal
                )
                && (aoe_simulation::unit_combat(u.kind).attack > 0
                    || matches!(
                        u.kind,
                        UnitKind::Captain | UnitKind::Monk | UnitKind::Engineer
                    ))
        })
    });
    let mut group = None;
    if formed.len() > 1 {
        group = Some(apply(
            world,
            player,
            PendingAction::Formation {
                unit_ids: formed,
                formation,
                destination: Some(destination),
                queued,
                attack_move,
            },
        ));
    } else {
        scalar.append(&mut formed);
    }
    if scalar.is_empty() {
        return group.unwrap_or(CommandResult::RejectedUnknownEntity);
    }
    let mut slots =
        (scalar.len() > 1).then(|| aoe_simulation::SelectionSlots::new(destination, scalar.len()));
    let mut accepted = Vec::new();
    let mut result = CommandResult::RejectedUnknownEntity;
    for (i, entity_id) in scalar.into_iter().enumerate() {
        let unit = world.unit(entity_id);
        let verdict = apply_with_slots(
            world,
            player,
            PendingAction::Move {
                entity_id,
                destination,
                queued: queued && unit.is_some(),
                attack_move: attack_move
                    && unit.is_some_and(|u| aoe_simulation::unit_combat(u.kind).attack > 0),
            },
            None,
            slots.as_mut(),
        );
        if verdict == CommandResult::Accepted {
            accepted.push(entity_id);
        }
        if i == 0 || verdict == CommandResult::Accepted {
            result = verdict;
        }
    }
    if accepted.len() > 1 {
        world.share_selection_waypoint(&accepted, destination, queued, attack_move);
    }
    if result == CommandResult::Accepted {
        result
    } else {
        group.unwrap_or(result)
    }
}

/// Reduce the original selection before it can be expanded into individual commands.
/// Moves with an independently selected Engineer still go through army admission.
pub(super) fn keep_commanders(world: &GameWorld, action: &mut PendingAction) {
    use PendingAction as A;
    // Dismiss each selected officer. Dismissal releases the soldiers
    // under a selected Captain, even when the box includes the General.
    if let A::Delete { entity_ids } = action {
        let selected: std::collections::BTreeSet<_> = entity_ids.iter().copied().collect();
        entity_ids.retain(|&id| world.captain_of(id).is_none_or(|c| !selected.contains(&c)));
        return;
    }
    // A manifest, shape or stance applies to the selected group as one.
    // Keep its members together, except those finishing a direct order.
    if let A::Load { unit_ids, .. }
    | A::Stance { unit_ids, .. }
    | A::Formation {
        unit_ids,
        destination: None,
        ..
    } = action
    {
        let leaders: std::collections::BTreeSet<_> = unit_ids.iter().copied().collect();
        unit_ids.retain(|&id| {
            world.captain_of(id).is_none_or(|leader| {
                !leaders.contains(&leader) || world.captain_controller(id).is_some()
            })
        });
        return;
    }
    let ids = match action {
        A::Hunt { unit_ids, .. } | A::StopSelection(unit_ids) | A::PatrolSelection(unit_ids, _) => {
            unit_ids
        }
        A::Build { builder_ids, .. }
        | A::BuildWall { builder_ids, .. }
        | A::BuildGate { builder_ids, .. }
        | A::BuildBridge { builder_ids, .. }
        | A::Construct { builder_ids, .. } => builder_ids,
        A::MoveSelection(order) => &mut order.unit_ids,
        _ => return,
    };
    if ids.len() > 1
        && ids
            .iter()
            .any(|&id| world.unit(id).is_some_and(|u| u.kind.army_leader()))
    {
        *ids = world.captain_selection(ids);
    }
}

/// Accepted overrides apply detachment after the order succeeds. Formation
/// marches and attacks resolve commandership within their simulation paths.
pub(super) fn commanded_units(
    world: &GameWorld,
    action: &PendingAction,
) -> Option<(Vec<EntityId>, Option<aoe_core::WorldPosition>)> {
    match action {
        PendingAction::Formation {
            unit_ids,
            destination: march @ None,
            ..
        } => Some((unit_ids.clone(), *march)),
        PendingAction::Build { builder_ids, .. }
        | PendingAction::BuildWall { builder_ids, .. }
        | PendingAction::BuildGate { builder_ids, .. }
        | PendingAction::BuildBridge { builder_ids, .. }
        | PendingAction::Construct { builder_ids, .. } => Some((builder_ids.clone(), None)),
        // issue_stop already holds a delegated Captain. Replaying a second
        // override here would return him straight to the General.
        PendingAction::StopSelection(ids) => Some((
            ids.iter()
                .copied()
                .filter(|&id| world.general_of(id).is_none())
                .collect(),
            None,
        )),
        PendingAction::Stop { entity_id } if world.general_of(*entity_id).is_some() => None,
        PendingAction::AutoScout {
            entity_id,
            enabled: true,
        } => Some((vec![*entity_id], None)),
        PendingAction::CaptainPacify { entity_id, .. } => Some((vec![*entity_id], None)),
        PendingAction::Load { unit_ids, .. } | PendingAction::Hunt { unit_ids, .. } => {
            Some((unit_ids.clone(), None))
        }
        PendingAction::Patrol(entity_id, _)
        | PendingAction::Move { entity_id, .. }
        | PendingAction::Stop { entity_id }
        | PendingAction::DropOff { entity_id, .. }
        | PendingAction::Garrison { entity_id, .. } => Some((vec![*entity_id], None)),
        _ => None,
    }
}
