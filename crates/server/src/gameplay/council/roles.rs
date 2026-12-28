//! Commands of the four specialist seats, using only the player's named roster.
use super::super::economy::wire_kind;
use super::*;
use PendingAction as A;
use aoe_protocol::{
    AbbotCommand as Church, RangerCommand as Scout, ResourceKind as Resource, TradeResource,
};

pub(super) fn duties(role: &str) -> Option<&'static str> {
    Some(match role {
        "Admiral" => {
            "Read fleets. control_zone, blockade, scout_sea with a named ship. ferry unloads a TransportShip at a named shore. raise_captain at a Dock."
        }
        "Spymaster" => {
            "Read threat_map. scout, watch or track using a Ranger at a named place. Build an outpost. raise_ranger at Stable."
        }
        "HighChaplain" => {
            "Read relics. attach an Abbot to a General or town, relics with Abbot actor collects them, convert with Monk against a visible contact, monastery builds near a place, raise_abbot at Monastery."
        }
        "MasterOfCoin" => {
            "Read trade. route sends a cart or cog to an allied trade post. carts at Market. market sells one lot of item Wood, Food or Stone above threshold, or buys if buy=true below threshold. tribute sends amount of item to Realm name in place, always requires the King. raise_merchant at Market."
        }
        _ => return None,
    })
}

pub(super) fn resolve(
    w: &GameWorld,
    p: PlayerId,
    role: &str,
    c: &Call,
    places: &[view::Place],
) -> Result<(EntityId, A, [u32; 4]), &'static str> {
    let id = places
        .iter()
        .find(|r| r.name == c.actor)
        .ok_or("unknown officer or building")?
        .id;
    let report = w.hierarchy_alerts(p).and_then(|alerts| {
        alerts
            .iter()
            .find(|a| format!("Report {}", a.id) == c.place)
            .map(|a| view::Place {
                name: c.place.clone(),
                id: EntityId(u32::MAX),
                at: a.place.tile,
                report: a.text.clone(),
            })
    });
    let place = || {
        places
            .iter()
            .find(|r| r.name == c.place)
            .or(report.as_ref())
            .ok_or("unknown destination")
    };
    let own = |kind| {
        w.unit(id)
            .is_some_and(|u| u.player == p && u.kind == kind && u.hp > 0)
    };
    if role == "MasterOfCoin"
        && matches!(c.tool.as_str(), "market" | "tribute" | "carts")
        && !w
            .building(id)
            .is_some_and(|b| b.player == p && b.kind == B::Market && b.is_complete())
    {
        return Err("select an owned Market");
    }
    let mut cost = [0; 4];
    let action = match (role, c.tool.as_str()) {
        ("Spymaster", "watch" | "track" | "scout") if own(U::Ranger) => {
            let at = place()?.at;
            let command = if c.tool == "watch" {
                Scout::Watch { at }
            } else {
                Scout::Sweep { at }
            };
            A::Ranger {
                ranger_id: id,
                command,
            }
        }
        ("HighChaplain", "attach" | "relics") if own(U::Abbot) => {
            let command = if c.tool == "relics" {
                Church::CollectRelics
            } else {
                let target = place()?;
                if target.name.starts_with("General ") {
                    Church::AttachGeneral { general: target.id }
                } else {
                    Church::AttachTown { at: target.at }
                }
            };
            A::Abbot {
                abbot_id: id,
                command,
            }
        }
        ("HighChaplain", "convert") if own(U::Monk) => {
            let target = place()?;
            if !target.name.starts_with("Contact ") || !w.unit_visible_to(p, target.id) {
                return Err("contact out of sight");
            }
            A::Attack {
                entity_id: id,
                target_id: target.id,
            }
        }
        ("Admiral", "control_zone" | "blockade" | "scout_sea")
            if w.unit(id)
                .is_some_and(|u| u.player == p && u.kind.is_naval() && !u.kind.is_trader()) =>
        {
            let destination =
                WorldPosition::from_tile_center(place()?.at).map_err(|_| "invalid route")?;
            if c.tool == "control_zone" {
                A::Patrol(id, destination)
            } else {
                A::Move {
                    entity_id: id,
                    destination,
                    queued: false,
                    attack_move: c.tool == "blockade",
                }
            }
        }
        ("Admiral", "ferry") if own(U::TransportShip) => A::Unload {
            transport_id: id,
            destination: place()?.at,
        },
        ("MasterOfCoin", "route")
            if w.unit(id)
                .is_some_and(|u| u.player == p && u.kind.is_trader()) =>
        {
            let target = place()?;
            if !target.name.starts_with("Trade post ") {
                return Err("choose an allied trade post");
            }
            A::AlliedTrade(id, target.at)
        }
        ("MasterOfCoin", "tribute") => {
            let other = w
                .players()
                .find(|r| r.player != p && format!("Realm {}", r.player.0) == c.place)
                .ok_or("unknown realm")?;
            let (index, resource) = match c.item.as_str() {
                "Wood" => (1, Resource::Wood),
                "Food" => (0, Resource::Food),
                "Stone" => (3, Resource::Stone),
                "Gold" => (2, Resource::Gold),
                _ => return Err("unknown resource"),
            };
            if c.amount == 0 {
                return Err("tribute must be positive");
            }
            let fee = u64::from(aoe_simulation::tribute_fee_permyriad(
                w.player_economy(p).ok_or("no treasury")?.researched,
            ));
            let amount = u64::from(c.amount);
            cost[index] = u32::try_from(amount + (amount * fee).div_ceil(10_000))
                .map_err(|_| "tribute too large")?;
            A::Tribute {
                market: id,
                player: other.player,
                resource,
                amount: c.amount,
            }
        }
        ("MasterOfCoin", "market") => {
            let economy = w.player_economy(p).ok_or("no market")?;
            let market = economy.market_prices;
            let (index, resource, price) = match c.item.as_str() {
                "Wood" => (1, TradeResource::Wood, market.wood),
                "Food" => (0, TradeResource::Food, market.food),
                "Stone" => (3, TradeResource::Stone, market.stone),
                _ => return Err("unknown commodity"),
            };
            let n = view::stock(w, p)[index];
            if c.buy && n >= c.threshold
                || !c.buy && n.checked_sub(100).is_none_or(|left| left < c.threshold)
            {
                return Err("threshold not reached");
            }
            if c.buy {
                cost[2] = aoe_simulation::MARKET_RULES.buy_cost_with(price, economy.researched);
            } else {
                cost[index] = 100;
            }
            A::MarketTrade {
                building_id: id,
                resource,
                buy: c.buy,
                lots: 1,
            }
        }
        pair => {
            let kind = match pair {
                ("MasterOfCoin", "carts") => U::TradeCart,
                ("MasterOfCoin", "raise_merchant") => U::Merchant,
                ("HighChaplain", "raise_abbot") => U::Abbot,
                ("Admiral", "raise_captain") => U::Captain,
                ("Spymaster", "raise_ranger") => U::Ranger,
                _ => return Err("wrong role, tool or executor"),
            };
            let s = w
                .player_unit_training(p, kind)
                .ok_or("training unavailable")?
                .cost;
            cost = [s.food, s.wood, s.gold, s.stone];
            A::Train {
                building_id: id,
                kind: wire_kind(kind),
            }
        }
    };
    Ok((id, action, cost))
}
