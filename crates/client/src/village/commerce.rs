//! Far-view commerce report, planned from every owned building and independent
//! of the building selection.
use super::{Client, construction, owner, production};
use crate::building_ui::{self, availability};
use aoe_core::{EntityId, PlayerId, TileCoord};
use aoe_protocol::{
    BuildingKind, ConstructionState, GameplayBuildingState, GameplayPlayerState, Tech, UnitKind,
};

/// Market id (-1 none), wood/food/stone prices, then per technology code its
/// availability code and the building that would research it (-1 none), then
/// per unit kind (`UnitKind` order) the best availability code over all owned
/// buildings that can train it: 1 when one could train it now, 11 when no owned
/// building can. One candidate per building kind keeps the research part bounded
/// by the technology table, not by how many buildings a kingdom owns.
pub(super) fn report<'a>(
    buildings: impl IntoIterator<Item = &'a GameplayBuildingState>,
    player: Option<&GameplayPlayerState>,
    owner: PlayerId,
    completed: u32,
) -> Vec<f64> {
    let mut market = None;
    let mut researching: aoe_protocol::TechMask = 0;
    let mut candidate: [Option<&GameplayBuildingState>; 256] = [None; 256];
    // For completed owned sites, training depends only on the kind (including
    // imported kinds), a full queue and an existing or queued Steward.
    // Research still considers each actual queue and building id below.
    let mut seen = [[[false; 2]; 2]; 256];
    let mut producers = Vec::new();
    for b in buildings {
        if b.player != owner || b.hp == 0 {
            continue;
        }
        for tech in b.queued_technologies() {
            researching |= tech.bit();
        }
        if b.construction != ConstructionState::Complete {
            continue;
        }
        let full = b.production_queue.len() >= aoe_protocol::MAX_PRODUCTION_QUEUE;
        let steward = production::has_steward(b);
        let known = &mut seen[b.kind as usize][usize::from(full)][usize::from(steward)];
        if !*known {
            producers.push((b, steward));
            *known = true;
        }
        if b.kind == BuildingKind::Market && market.is_none() {
            market = Some(b.id);
        }
        // Shorter queues start research sooner.
        let slot = &mut candidate[b.kind as usize];
        if (*slot)
            .is_none_or(|c| (b.production_queue.len(), b.id) < (c.production_queue.len(), c.id))
        {
            *slot = Some(b);
        }
    }
    let prices = player.map_or(aoe_protocol::MarketPrices::default(), |p| p.market_prices);
    let mut v = vec![
        market.map_or(-1.0, |id| f64::from(id.0)),
        f64::from(prices.wood),
        f64::from(prices.food),
        f64::from(prices.stone),
    ];
    let none = [availability::Availability::Unavailable.number(), -1.0];
    let mut research = [none; Tech::CODE_COUNT];
    for r in &building_ui::content::menu_rules().techs {
        let duplicate = researching & (1_u128 << r.tech) != 0;
        if let Some(b) = candidate[usize::from(r.building)] {
            let code = availability::research(b, player, owner, completed, duplicate, r).number();
            research[usize::from(r.tech)] = [code, f64::from(b.id.0)];
        }
    }
    v.extend_from_slice(research.as_flattened());
    for kind in UnitKind::ALL {
        v.push(unit_code(&producers, player, owner, kind));
    }
    v
}

fn unit_code(
    producers: &[(&GameplayBuildingState, bool)],
    player: Option<&GameplayPlayerState>,
    owner: PlayerId,
    kind: UnitKind,
) -> f64 {
    use availability::Availability::{Construction, Ready, Requirement, Unavailable};
    let mut best: Option<(bool, bool, u8)> = None;
    for &(b, steward) in producers {
        let code = if kind == UnitKind::Steward && steward {
            availability::Availability::Unavailable
        } else {
            availability::training(b, player, owner, kind)
        };
        if matches!(code, Ready) {
            return Ready.number();
        }
        if !building_ui::rules(b.kind).trains(kind as u16) {
            continue;
        }
        // Prefer a reason that names the real obstacle over "unavailable" or "still building".
        let rank = (
            matches!(code, Unavailable),
            matches!(code, Construction),
            code as u8,
        );
        best = Some(best.map_or(rank, |old| old.min(rank)));
    }
    best.map_or(Requirement.number(), |(_, _, code)| f64::from(code))
}

#[inline(never)]
pub(in super::super) fn commerce(client: &Client) -> Vec<f64> {
    let owner = owner(client);
    let player = client.village.players.iter().find(|p| p.player == owner);
    report(
        super::own_buildings(client, owner),
        player,
        owner,
        construction::completed(client),
    )
}

/// Right-clicking a complete Market or Dock, own or allied, with Trade Carts or
/// Cogs selected sends them shuttling between it and the farthest other own one
/// (an allied one: between it and the nearest own one). An allied building is
/// known by position only, so it is named by its tile.
pub(super) fn trade_interact(client: &mut Client, point: aoe_core::ScreenPoint) -> bool {
    let Some((building_id, tile, ids)) = trade_target(client, point) else {
        return false;
    };
    for &entity_id in &ids {
        let sequence = client.next_sequence;
        let message = match (building_id, tile) {
            (Some(building_id), _) => aoe_protocol::GameplayClientMessage::TradeOrder {
                sequence,
                entity_id,
                building_id,
            },
            (None, Some(tile)) => aoe_protocol::GameplayClientMessage::AlliedTradeOrder {
                sequence,
                entity_id,
                tile,
            },
            (None, None) => continue,
        };
        super::orders::send(client, message);
    }
    true
}

/// An own building by id or an allied one by tile, and the selected traders.
type TradeTarget = (Option<EntityId>, Option<TileCoord>, Vec<EntityId>);

/// The trade a right-click at `point` would order; none without traders for it.
pub(super) fn trade_target(client: &Client, point: aoe_core::ScreenPoint) -> Option<TradeTarget> {
    let own = construction::target(client, point).map(|b| {
        (
            b.kind,
            b.id,
            b.construction == aoe_protocol::ConstructionState::Complete,
        )
    });
    let (kind, building_id, tile) = match own {
        Some((kind, id, true)) => (kind, Some(id), None),
        Some(_) => return None,
        None => {
            let at = construction::origin(client, point)?;
            let (kind, tile) = [BuildingKind::Market, BuildingKind::Dock]
                .into_iter()
                .find_map(|k| super::diplomacy::trade_site(client, k, at).map(|t| (k, t)))?;
            (kind, None, Some(tile))
        }
    };
    if !matches!(kind, BuildingKind::Market | BuildingKind::Dock) {
        return None;
    }
    let ids: Vec<_> = client
        .selected
        .units
        .iter()
        .copied()
        .filter(|id| {
            client.units.get(id).is_some_and(|u| {
                u.player == owner(client)
                    && u.hp > 0
                    && match u.kind {
                        UnitKind::TradeCart => kind == BuildingKind::Market,
                        UnitKind::TradeCog => kind == BuildingKind::Dock,
                        _ => false,
                    }
            })
        })
        .collect();
    (!ids.is_empty()).then_some((building_id, tile, ids))
}
