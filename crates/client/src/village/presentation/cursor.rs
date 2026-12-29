//! What the right button would do under the pointer, as the HUD's cursor code.
//! `web/interface/controls/cursors.js` names each code and draws its cursor.
use super::super::picking::Hover;
use super::super::{commerce, construction, garrison, navy, orders, rally, relics, selection};
use super::{Client, owner, passable};
use aoe_protocol::{BuildingKind, ConstructionState, GameplayBuildingState, UnitKind};

const NONE: f64 = 0.0;
const GATHER: f64 = 1.0;
const MOVE: f64 = 2.0;
const FORBIDDEN: f64 = 3.0;
const ATTACK: f64 = 4.0;
const HUNT: f64 = 5.0;
const FISH: f64 = 6.0;
const FORAGE: f64 = 7.0;
const CHOP: f64 = 8.0;
const MINE_GOLD: f64 = 9.0;
const BUILD: f64 = 10.0;
const RELIC_PICKUP: f64 = 13.0;
const MINE_STONE: f64 = 15.0;
const MEAT: f64 = 16.0;
const REPAIR: f64 = 17.0;
const UNLOAD: f64 = 18.0;
const TRADE: f64 = 19.0;
const CONVERT: f64 = 20.0;
const RALLY: f64 = 21.0;
/// The first of four: unloading food, wood, gold or stone.
const DROP_OFF: f64 = 22.0;

/// The cursor before a hovered resource is refined to the work on it (see
/// `gather_cursor`). `resource`: the pointer is on one a worker can gather.
pub(super) fn contextual(client: &Client, pointer: Option<&Hover<'_>>, resource: bool) -> f64 {
    let armed =
        client.village.move_cursor || client.village.placement.is_some() || client.drag.is_some();
    if selection::owned_units(client).next().is_none() {
        return match client.pointer {
            Some(_) if !armed && client.selected.units.is_empty() => {
                pointer.map_or(NONE, |pointer| building(client, pointer))
            }
            _ => NONE,
        };
    }
    let order = if resource {
        GATHER
    } else if client.pointer.is_some_and(|p| passable(client, p)) {
        MOVE
    } else {
        FORBIDDEN
    };
    let (false, Some(point), Some(pointer)) = (armed, client.pointer, pointer) else {
        return order;
    };
    let actor = pointer.actor();
    if client.village.garrison_cursor {
        garrison::target(client, point)
            .map_or(FORBIDDEN, |building| garrison::hover(client, building))
    } else if client.village.unload_cursor || navy::shore(client, point) {
        UNLOAD
    } else if let Some(cursor) = navy::hover(client, actor) {
        cursor
    } else if actor.is_some_and(|(id, _, _)| relics::pickup_monk(client, id).is_some()) {
        RELIC_PICKUP
    } else if let Some((id, true, _)) = actor {
        if construction::villagers(client).is_empty() {
            ATTACK
        } else if meat(client, id) {
            MEAT
        } else if barren(client, id) {
            order
        } else {
            HUNT
        }
    } else if actor.is_some_and(|a| a.2)
        || (actor.is_none() && !resource && pointer.enemy_building().is_some())
    {
        // An attack order from Monks alone is a conversion.
        if selection::owned_units(client).all(|u| u.kind == UnitKind::Monk) {
            CONVERT
        } else {
            ATTACK
        }
    } else if actor.is_some() || resource {
        order
    } else if let Some(building) = garrison::target(client, point) {
        garrison::hover(client, building)
    } else if let Some(load) = garrison::unload_hover(client, point) {
        load.map_or(MOVE, |kind| DROP_OFF + f64::from(kind as u8))
    } else if commerce::trade_target(client, point).is_some() {
        TRADE
    } else {
        construction::target(client, point)
            .and_then(|b| work(client, b))
            .unwrap_or(order)
    }
}

/// With a building and no unit selected the right button attacks from it or
/// sets its rally point.
fn building(client: &Client, pointer: &Hover<'_>) -> f64 {
    if client.selected.building_id.is_none() {
        NONE
    } else if orders::building_attack(client, pointer).is_some() {
        ATTACK
    } else if rally::rally_buildings(&client.village.buildings, &client.selected, owner(client))
        .is_empty()
    {
        NONE
    } else {
        RALLY
    }
}

/// Herdables and carcasses are butchered; other animals are hunted.
fn meat(client: &Client, id: aoe_core::EntityId) -> bool {
    client
        .village
        .animals
        .iter()
        .any(|a| a.id == id && (a.kind.is_herdable() || a.hp == 0))
}

/// A grazer that gives no food cannot be hunted.
fn barren(client: &Client, id: aoe_core::EntityId) -> bool {
    client
        .village
        .animals
        .iter()
        .any(|a| a.id == id && a.kind.rules().food == 0 && !a.kind.is_predator())
}

/// The work the selected workers would do on an own building.
fn work(client: &Client, b: &GameplayBuildingState) -> Option<f64> {
    let builds = !construction::builders(client).is_empty();
    let worker = if b.kind == BuildingKind::FishTrap {
        !builds && !construction::ship_builders(client).is_empty()
    } else {
        builds
    };
    if !worker {
        None
    } else if b.construction == ConstructionState::UnderConstruction {
        Some(BUILD)
    } else if b.hp < b.max_hp {
        Some(REPAIR)
    } else {
        match b.kind {
            // An Engineer builds and repairs but gathers nothing.
            BuildingKind::Farm if !construction::villagers(client).is_empty() => Some(FORAGE),
            BuildingKind::FishTrap => Some(FISH),
            _ => None,
        }
    }
}

/// The gather cursor names the work, as AoE2's do: a fishing hook over fish
/// (never a builder's hammer), a basket over berries, an axe over trees and a
/// pick over gold or over stone.
pub(in super::super::super) fn gather_cursor(
    object: aoe_map::ObjectKind,
    kind: aoe_map::ResourceKind,
) -> f64 {
    match (object, kind) {
        (aoe_map::ObjectKind::ShoreFish | aoe_map::ObjectKind::DeepFish, _) => FISH,
        (_, aoe_map::ResourceKind::Food) => FORAGE,
        (_, aoe_map::ResourceKind::Wood) => CHOP,
        (_, aoe_map::ResourceKind::Gold) => MINE_GOLD,
        (_, aoe_map::ResourceKind::Stone) => MINE_STONE,
    }
}

/// True for a code of `gather_cursor`.
pub(super) fn gathers(code: f64) -> bool {
    (FISH..=MINE_GOLD).contains(&code) || code == MINE_STONE
}
