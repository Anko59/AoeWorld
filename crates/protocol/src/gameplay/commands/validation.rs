use super::*;

pub(in crate::gameplay) fn validate(message: &ClientMessage) -> Result<(), Error> {
    if let ClientMessage::CivicOrder { at, receiver, .. } = message {
        let valid = |tile: &TileCoord| tile.x >= 0 && tile.y >= 0;
        if !valid(at)
            || match receiver {
                aoe_core::CivicReceiver::Realm => false,
                aoe_core::CivicReceiver::Region(tile) | aoe_core::CivicReceiver::Local(tile) => {
                    !valid(tile)
                }
            }
        {
            return Err(Error::InvalidEconomyState);
        }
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
    | ClientMessage::GeneralMoveAloneSelectionOrder { destination, .. }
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
    if let ClientMessage::DeleteOrder { entity_ids, .. } = message
        && (entity_ids.is_empty()
            || entity_ids.len() > aoe_core::MAX_FORMATION_MEMBERS
            || entity_ids
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != entity_ids.len())
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::StanceOrder { unit_ids, .. }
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
    | ClientMessage::GeneralMoveAloneSelectionOrder {
        entity_ids: unit_ids,
        ..
    } = message
        && (unit_ids.is_empty()
            || unit_ids.len() > aoe_core::MAX_FORMATION_MEMBERS
            || unit_ids
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != unit_ids.len())
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::GeneralOrder {
        command: GeneralCommand::MoveAlone { destination },
        ..
    } = message
        && (destination.x < 0 || destination.y < 0)
    {
        return Err(Error::InvalidEconomyState);
    }
    if let ClientMessage::GeneralOrder {
        command: GeneralCommand::SetMix { mix },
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
