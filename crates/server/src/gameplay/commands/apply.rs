use super::*;

#[path = "apply/selections.rs"]
mod selections;

/// Accepted overrides apply detachment after the order succeeds. Formation
/// marches and attacks resolve commandership within their simulation paths.
fn commanded_units(
    action: &PendingAction,
) -> Option<(Vec<EntityId>, Option<aoe_core::WorldPosition>)> {
    match action {
        PendingAction::Formation {
            unit_ids,
            destination: march @ None,
            ..
        } => Some((unit_ids.clone(), *march)),
        PendingAction::StopSelection(ids) => Some((ids.clone(), None)),
        PendingAction::AutoScout {
            entity_id,
            enabled: true,
        } => Some((vec![*entity_id], None)),
        PendingAction::GeneralMoveAlone { entity_id, .. } => Some((vec![*entity_id], None)),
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

pub(in crate::gameplay) fn apply(
    world: &mut aoe_simulation::GameWorld,
    player: aoe_core::PlayerId,
    action: PendingAction,
) -> CommandResult {
    apply_prepared(world, player, action, None)
}

/// `apply`, with the read-only half of a group move already decided.
pub(in crate::gameplay) fn apply_prepared(
    world: &mut aoe_simulation::GameWorld,
    player: aoe_core::PlayerId,
    action: PendingAction,
    prepared: Option<aoe_simulation::PreparedFormationMove>,
) -> CommandResult {
    apply_with_slots(world, player, action, prepared, None)
}

fn apply_with_slots(
    world: &mut aoe_simulation::GameWorld,
    player: aoe_core::PlayerId,
    action: PendingAction,
    prepared: Option<aoe_simulation::PreparedFormationMove>,
    slots: Option<&mut aoe_simulation::SelectionSlots>,
) -> CommandResult {
    if world.relic_winner().is_some() {
        return CommandResult::RejectedInvalidTarget;
    }
    if world.defeated(player) && !matches!(&action, PendingAction::MatchChat { .. }) {
        return CommandResult::RejectedNotOwner;
    }
    let commanded = commanded_units(&action);
    let ordered = selections::ordered_units(&action);
    let result = match action {
        PendingAction::Deal(other, action) => world.deal_order(player, other, action),
        PendingAction::CouncilShare { .. } => Ok(()),
        PendingAction::Diplomacy {
            player: other,
            stance,
        } => {
            if stance == aoe_protocol::DiplomaticStance::Ally {
                world.offer_alliance(player, other)
            } else {
                world.declare_stance(player, other, stance)
            }
        }
        PendingAction::DiplomacyMessage {
            player: other,
            message,
        } => world.send_diplomacy(player, other, message),
        PendingAction::AlliedFlare(tile) => world.signal_allies(player, tile),
        PendingAction::MatchChat { audience, body } => {
            world.send_match_chat(player, audience, body)
        }
        PendingAction::AlliedVictory(enabled) => world.set_allied_victory(player, enabled),
        PendingAction::Tribute {
            player: other,
            market,
            resource,
            amount,
        } => world.send_tribute(player, other, market, resource, amount),
        PendingAction::Relic(action) => match action {
            aoe_protocol::RelicAction::PickUp { monk, relic } => {
                world.issue_pickup_relic(player, monk, relic)
            }
            aoe_protocol::RelicAction::Drop { monk } => world.issue_drop_relic(player, monk),
            aoe_protocol::RelicAction::Eject { monastery } => {
                world.issue_eject_relic(player, monastery)
            }
        },
        PendingAction::MoveSelection(order) => {
            return selections::move_selection(world, player, order);
        }
        PendingAction::AttackSelection {
            entity_ids,
            target_id,
        } => selections::attack_selection(world, player, &entity_ids, target_id),
        PendingAction::TrainBatch { building_ids, kind } => {
            return selections::apply_each(
                world,
                player,
                building_ids
                    .into_iter()
                    .map(|building_id| PendingAction::Train { building_id, kind }),
            );
        }
        PendingAction::StopSelection(ids) => world.issue_stop_selection(player, &ids),
        PendingAction::Patrol(entity_id, at) => world.issue_patrol(player, entity_id, at),
        PendingAction::PatrolSelection(entities, at) => {
            if world.issue_navy_patrol_selection(player, &entities, at) {
                Ok(())
            } else {
                return selections::apply_each(
                    world,
                    player,
                    entities.into_iter().map(|id| PendingAction::Patrol(id, at)),
                );
            }
        }
        PendingAction::VassalSettings {
            vassal_id,
            settings: [fortification, roads, speed],
        } => world.issue_vassal_settings(
            player,
            vassal_id,
            aoe_simulation::VassalSettings::new(fortification, roads, speed),
        ),
        PendingAction::Stance { unit_ids, stance } => world.issue_stance(player, &unit_ids, stance),
        PendingAction::Garrison {
            entity_id,
            building_id,
        } => world.issue_garrison(player, entity_id, building_id),
        PendingAction::DropOff {
            entity_id,
            building_id,
        } => world.issue_drop_off(player, entity_id, building_id),
        PendingAction::Ungarrison {
            building_id,
            entity_id,
        } => world.issue_ungarrison(player, building_id, entity_id),
        PendingAction::TownBell(building) => world.issue_town_bell(player, building),
        PendingAction::BackToWork(building) => world.issue_back_to_work(player, building),
        PendingAction::Trade(unit, building) => world.issue_trade(player, unit, building),
        PendingAction::AlliedTrade(unit, tile) => world.issue_trade_at(player, unit, tile),
        PendingAction::Load {
            unit_ids,
            transport_id,
        } => world.issue_load(player, &unit_ids, transport_id),
        PendingAction::Unload {
            transport_id,
            destination,
        } => {
            if world.issue_navy_ferry_from_transport(player, transport_id, destination) {
                Ok(())
            } else {
                world.issue_unload(player, transport_id, destination)
            }
        }
        PendingAction::Formation {
            unit_ids,
            formation,
            destination,
            queued,
            attack_move,
        } => match destination {
            Some(destination) => world.issue_prepared_formation_move(
                player,
                &unit_ids,
                formation,
                destination,
                queued,
                attack_move,
                prepared,
            ),
            None => world.issue_formation(player, &unit_ids, formation),
        },
        PendingAction::Each(actions) => {
            return selections::apply_each(world, player, actions.into_iter());
        }
        PendingAction::AutoScout { entity_id, enabled } => {
            world.issue_auto_scout(player, entity_id, enabled)
        }
        PendingAction::FarmReseed { building_id, add } => {
            world.issue_farm_reseed(player, building_id, add)
        }
        PendingAction::Abbot { abbot_id, command } => {
            use aoe_protocol::AbbotCommand as C;
            use aoe_simulation::AbbotOrder as O;
            world.issue_abbot_order(
                player,
                abbot_id,
                match command {
                    C::AttachGeneral { general } => O::AttachGeneral(general),
                    C::AttachTown { at } => O::AttachTown(at),
                    C::CollectRelics => O::CollectRelics,
                    C::Release => O::Release,
                },
            )
        }
        PendingAction::Ranger { ranger_id, command } => {
            use aoe_protocol::RangerCommand as C;
            use aoe_simulation::RangerOrder as O;
            world.issue_ranger_order(
                player,
                ranger_id,
                match command {
                    C::Sweep { at } => O::Sweep(at),
                    C::Watch { at } => O::Watch(at),
                    C::Release => O::Release,
                },
            )
        }
        PendingAction::Governor {
            governor_id,
            command,
        } => {
            use aoe_protocol::GovernorCommand as C;
            use aoe_simulation::GovernorOrder as O;
            world.issue_governor_order(
                player,
                governor_id,
                match command {
                    C::Focus { weights } => O::Focus(weights),
                    C::FoundTown { near } => O::FoundTown(near),
                    C::TrainSteward { at } => O::TrainSteward(at),
                    C::Release => O::Release,
                },
            )
        }
        PendingAction::StewardDismiss { steward_id } => {
            world.issue_steward_dismiss(player, steward_id)
        }
        PendingAction::StewardSettings {
            steward_id,
            settings,
        } => world.issue_steward_settings(player, steward_id, settings),
        PendingAction::SetRally {
            building_id,
            target,
        } => world.issue_set_rally(
            player,
            building_id,
            crate::gameplay::economy::native_rally(target),
        ),
        PendingAction::Stop { entity_id } => world.issue_stop(player, entity_id),
        PendingAction::Delete { entity_ids } => world.issue_delete(player, &entity_ids),
        PendingAction::GeneralMoveAlone {
            entity_id,
            destination,
        } => {
            if !world.config().valid_map_position(destination) {
                return CommandResult::RejectedInvalidDestination;
            }
            world.issue_general_move(player, entity_id, destination)
        }
        PendingAction::GeneralTraining { entity_id, enabled } => {
            world.issue_general_training(player, entity_id, enabled)
        }
        PendingAction::GeneralMix { entity_id, mix } => {
            world.issue_general_mix(player, entity_id, mix)
        }
        PendingAction::Hunt {
            unit_ids,
            animal_id,
        } => {
            if !world.animal(animal_id).is_some_and(|a| {
                a.owner == Some(player)
                    || world.visibility(player, a.position.tile_floor())
                        == aoe_simulation::TileVisibility::Visible
            }) {
                return CommandResult::RejectedInvalidTarget;
            }
            world.issue_hunt(player, &unit_ids, animal_id)
        }
        PendingAction::Move {
            entity_id,
            destination,
            queued,
            attack_move,
        } => {
            if world.animal(entity_id).is_some() {
                if queued {
                    return CommandResult::RejectedWrongUnitKind;
                }
                return match world.issue_herd(player, entity_id, destination) {
                    Ok(()) => CommandResult::Accepted,
                    Err(aoe_simulation::EconomyError::NotOwner) => CommandResult::RejectedNotOwner,
                    Err(_) => CommandResult::RejectedInvalidDestination,
                };
            }
            let Some(unit) = world.unit(entity_id) else {
                return CommandResult::RejectedUnknownEntity;
            };
            if unit.player != player {
                return CommandResult::RejectedNotOwner;
            }
            if !world.config().valid_map_position(destination) {
                return CommandResult::RejectedInvalidDestination;
            }
            if unit.kind == aoe_simulation::UnitKind::General {
                world.issue_player_formation_move(
                    player,
                    &[entity_id],
                    aoe_core::Formation::Line,
                    destination,
                    queued,
                    attack_move,
                )
            } else if let Some(slots) = slots {
                world
                    .issue_selection_leg(entity_id, slots, queued, attack_move)
                    .map(|_| ())
            } else if queued {
                world
                    .issue_queued_leg(entity_id, destination, attack_move)
                    .map(|_| ())
            } else if attack_move {
                world.issue_attack_move(entity_id, destination).map(|_| ())
            } else {
                world
                    .issue_move(entity_id, destination)
                    .map(|_| ())
                    .map_err(aoe_simulation::EconomyError::Movement)
            }
        }
        PendingAction::Gather {
            entity_id,
            resource_id,
        } => world.issue_gather(player, entity_id, resource_id),
        PendingAction::Attack {
            entity_id,
            target_id,
        } => selections::attack_selection(world, player, &[entity_id], target_id),
        PendingAction::CancelProduction {
            building_id,
            entry_id,
            batch,
        } => world.issue_cancel_production(player, building_id, entry_id, batch),
        PendingAction::Train { building_id, kind } => world.issue_train(
            player,
            building_id,
            crate::gameplay::economy::native_kind(kind),
        ),
        PendingAction::Build {
            builder_ids,
            kind,
            origin,
            queued,
        } => world
            .issue_build(
                player,
                &builder_ids,
                crate::gameplay::economy::native_building(kind),
                origin,
                queued,
            )
            .map(|_| ()),
        PendingAction::BuildGate {
            builder_ids,
            kind,
            origin,
            vertical,
            queued,
        } => {
            let kind = crate::gameplay::economy::native_building(kind);
            world
                .issue_build_gate(player, &builder_ids, kind, origin, vertical, queued)
                .map(|_| ())
        }
        PendingAction::Camp { index, camp } => world.set_camp(player, index.into(), camp),
        PendingAction::RaiseArmy { place, mix } => {
            world.issue_raise_army(player, place, &mix).map(|_| ())
        }
        PendingAction::CancelArmy(order) => world.issue_cancel_army(player, order),
        PendingAction::BuildBridge {
            builder_ids,
            from,
            to,
            queued,
        } => world
            .issue_build_bridge(player, &builder_ids, from, to, queued)
            .map(|_| ()),
        PendingAction::BuildWall {
            builder_ids,
            kind,
            from,
            to,
            queued,
        } => world
            .issue_build_wall(
                player,
                &builder_ids,
                crate::gameplay::economy::native_building(kind),
                from,
                to,
                queued,
            )
            .map(|_| ()),
        PendingAction::Construct {
            builder_ids,
            building_id,
        } => world.issue_construct(player, &builder_ids, building_id),
        PendingAction::CancelConstruction { building_id } => {
            world.issue_cancel_construction(player, building_id)
        }
        PendingAction::Farm { entity_id, farm_id } => world.issue_farm(player, entity_id, farm_id),
        PendingAction::Research { building_id, tech } => world.issue_research(
            player,
            building_id,
            crate::gameplay::economy::native_tech(tech),
        ),
        PendingAction::MarketTrade {
            building_id,
            resource,
            buy,
            lots,
        } => world
            .issue_market_trade(
                player,
                building_id,
                crate::gameplay::economy::native_trade(resource),
                buy,
                lots,
            )
            .map(|_| ()),
    };
    use aoe_simulation::{EconomyError as E, GameWorldError as W};
    if result.is_ok() {
        world.release_ranger_scouts(player, &ordered);
    }
    if result.is_ok()
        && let Some((ids, march)) = commanded
    {
        world.general_player_order(player, &ids, march);
    }
    match result {
        Ok(()) => CommandResult::Accepted,
        Err(E::UnknownEntity | E::Movement(W::UnknownEntity)) => {
            CommandResult::RejectedUnknownEntity
        }
        Err(E::StewardExists) => CommandResult::RejectedStewardExists,
        Err(E::GovernorExists) => CommandResult::RejectedGovernorExists,
        Err(E::UnmetRealm) => CommandResult::RejectedUnmetRealm,
        Err(E::CouncillorExists) => CommandResult::RejectedCouncillorExists,
        Err(E::InvalidStewardSettings) => CommandResult::RejectedInvalidStewardSettings,
        Err(E::GarrisonFull) => CommandResult::RejectedGarrisonFull,
        Err(
            E::InvalidTarget
            | E::InvalidVassalSettings
            | E::InvalidDiplomaticSeat
            | E::DiplomacyAtWar
            | E::DiplomacyTruce,
        ) => CommandResult::RejectedInvalidTarget,
        Err(E::InvalidTributeAmount | E::InvalidResource) => CommandResult::RejectedInvalidResource,
        Err(E::InsufficientResources) => CommandResult::RejectedInsufficientResources,
        Err(E::NotOwner) => CommandResult::RejectedNotOwner,
        Err(E::WrongUnitKind) => CommandResult::RejectedWrongUnitKind,
        Err(E::ResourceFull) => CommandResult::RejectedResourceFull,
        Err(E::InsufficientFood) => CommandResult::RejectedInsufficientFood,
        Err(E::PopulationCap) => CommandResult::RejectedPopulationCap,
        Err(E::TrainingQueueFull) => CommandResult::RejectedTrainingQueueFull,
        Err(E::NotBuildable) => CommandResult::RejectedNotBuildable,
        Err(E::RequirementMissing) => CommandResult::RejectedRequirementMissing,
        Err(E::InvalidFootprint) => CommandResult::RejectedInvalidPlacement,
        Err(E::UnexploredFootprint) => CommandResult::RejectedUnexploredPlacement,
        Err(E::UnderConstruction) => CommandResult::RejectedUnderConstruction,
        Err(E::AlreadyComplete) => CommandResult::RejectedAlreadyComplete,
        Err(E::FarmUnavailable) => CommandResult::RejectedFarmUnavailable,
        Err(E::NotResearchable) => CommandResult::RejectedNotResearchable,
        Err(E::AlreadyResearched) => CommandResult::RejectedAlreadyResearched,
        Err(E::ResearchBusy) => CommandResult::RejectedResearchBusy,
        Err(E::RequiresCastleAge) => CommandResult::RejectedRequiresCastleAge,
        Err(E::RequiresImperialAge) => CommandResult::RejectedRequiresImperialAge,
        Err(E::RequiresFeudalAge) => CommandResult::RejectedRequiresFeudalAge,
        Err(E::NoMarket) => CommandResult::RejectedNoMarket,
        Err(E::TechRequirementMissing) => CommandResult::RejectedTechRequirement,
        Err(E::Capacity) => CommandResult::RejectedWorldLimit,
        Err(E::OrderTooLarge) => CommandResult::RejectedOrderTooLarge,
        Err(E::NoAttackPosition | E::Movement(W::Unreachable)) => {
            CommandResult::RejectedUnreachable
        }
        Err(E::Movement(W::PathBudgetExceeded)) => CommandResult::RejectedPathBudgetExceeded,
        Err(E::Movement(W::Environment(_))) => CommandResult::RejectedResourceUnavailable,
        Err(_) => CommandResult::RejectedInvalidDestination,
    }
}
