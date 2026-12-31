use super::*;

pub(in crate::gameplay) fn validate(message: &ClientMessage) -> Result<(), Error> {
    if let ClientMessage::GeneralOrder { order, .. } = message
        && (order.destination().is_some_and(|p| p.x < 0 || p.y < 0)
            || matches!(order,aoe_core::GeneralOrder::Form { captains, .. }
                if !aoe_core::general_roster_fits(usize::from(*captains),0)))
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::DealOrder { action, .. } = message
        && !action.valid()
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::MatchChatOrder { body, .. } = message
        && !body.valid()
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::AlliedFlareOrder { tile, .. } = message
        && (tile.x < 0 || tile.y < 0)
    {
        return Err(Error::InvalidEconomyState);
    }
    if matches!(
        message,
        ClientMessage::ManagerReserveOrder {
            share: Some(101..),
            ..
        }
    ) {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::VassalSettingsOrder { settings, .. } = message
        && settings.iter().any(|&value| value > 100)
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::DiplomacyMessageOrder { message, .. } = message
        && !message.valid_request()
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::TrainBatchOrder { building_ids, .. } = message
        && !(1..=MAX_TRAIN_BATCH).contains(&building_ids.len())
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::PatrolOrder { destination, .. }
    | ClientMessage::PatrolSelectionOrder { destination, .. }
    | ClientMessage::CaptainPacifySelectionOrder { destination, .. }
    | ClientMessage::MoveSelectionOrder { destination, .. } = message
        && (destination.x < 0 || destination.y < 0)
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::MarketTradeOrder { lots, .. } = message
        && !(1..=MARKET_MAX_LOTS).contains(lots)
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::DeleteOrder {
        entity_ids: unit_ids,
        ..
    }
    | ClientMessage::StanceOrder { unit_ids, .. }
    | ClientMessage::StopOrder { unit_ids, .. }
    | ClientMessage::AutoScoutOrder { unit_ids, .. }
    | ClientMessage::MoveSelectionOrder { unit_ids, .. }
    | ClientMessage::AttackSelectionOrder {
        entity_ids: unit_ids,
        ..
    }
    | ClientMessage::GatherSelectionOrder {
        entity_ids: unit_ids,
        ..
    }
    | ClientMessage::PatrolSelectionOrder {
        entity_ids: unit_ids,
        ..
    }
    | ClientMessage::GarrisonSelectionOrder {
        entity_ids: unit_ids,
        ..
    }
    | ClientMessage::DropOffSelectionOrder {
        entity_ids: unit_ids,
        ..
    }
    | ClientMessage::CaptainPacifySelectionOrder {
        entity_ids: unit_ids,
        ..
    } = message
        && !ClientMessage::valid_selection(unit_ids)
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::CaptainOrder {
        command: CaptainCommand::Pacify { destination },
        ..
    } = message
        && (destination.x < 0 || destination.y < 0)
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::AbbotOrder {
        command: AbbotCommand::AttachTown { at },
        ..
    } = message
        && at.checked().is_err()
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::RangerOrder {
        command: RangerCommand::Sweep { at } | RangerCommand::Watch { at },
        ..
    } = message
        && at.checked().is_err()
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::GovernorOrder { command, .. } = message {
        let valid = match command {
            GovernorCommand::Focus { weights } => {
                weights.iter().all(|&w| w <= 100) && weights.iter().any(|&w| w > 0)
            }
            GovernorCommand::FoundTown { near: tile }
            | GovernorCommand::TrainSteward { at: tile } => tile.checked().is_ok(),
            GovernorCommand::Release => true,
        };
        if !valid {
            return Err(Error::InvalidEconomyState);
        }
    }
    if let ClientMessage::CaptainOrder {
        command: CaptainCommand::SetMix { mix },
        ..
    } = message
        && mix.iter().any(|&share| share > 100)
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::FormationOrder {
        unit_ids,
        destination,
        queued,
        attack_move,
        ..
    } = message
    {
        if unit_ids.is_empty()
            || unit_ids.len() > aoe_core::MAX_FORMATION_MEMBERS
            || destination.is_some_and(|p| p.x < 0 || p.y < 0)
            || (destination.is_none() && (*queued || *attack_move))
        {
            return Err(Error::InvalidEconomyState);
        }
        let unique = unit_ids.iter().collect::<std::collections::BTreeSet<_>>();
        if unique.len() != unit_ids.len() {
            return Err(Error::InvalidEconomyState);
        }
    }
    Ok(())
}

impl ClientMessage {
    /// Shared by wire decoding and SDK orders dispatched without serialization.
    pub fn valid_selection(ids: &[EntityId]) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        (1..=aoe_core::MAX_FORMATION_MEMBERS).contains(&ids.len())
            && ids.iter().all(|id| seen.insert(*id))
    }
}
