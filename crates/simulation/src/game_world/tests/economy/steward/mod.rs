mod adoption;
mod bulk;
mod farming;
mod governor;
mod kingdom;
mod manager;
mod movement;
mod office;
mod realm;
mod resources;
mod settings;
mod territory;
use super::*;
use crate::{Age, Stockpile};

fn setup() -> (GameWorld, EntityId) {
    setup_in(village().0)
}

fn setup_in(mut w: GameWorld) -> (GameWorld, EntityId) {
    // A domain grows only over ground its owner has explored.
    fixture::survey(&mut w, PlayerId(0), TileCoord::new(100, 100), 150);
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    let town_center = w
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(90, 90, 4, 4),
            true,
        )
        .unwrap();
    for x in [15, 18, 21] {
        w.insert_building(
            PlayerId(0),
            BuildingKind::House,
            aoe_core::TileRect::from_xywh(x, 150, 2, 2),
            true,
        )
        .unwrap();
    }
    (w, town_center)
}

fn trained(w: &mut GameWorld, town_center: EntityId) -> EntityId {
    w.issue_train(PlayerId(0), town_center, UnitKind::Steward)
        .unwrap();
    let ticks = 60 * w.config().tick_hz + 20;
    advance(w, ticks);
    // It went in by itself: these tests seat it by hand, and start with
    // training off.
    let held = w.building(town_center).and_then(|b| {
        let inside = b.garrison.iter();
        inside
            .filter(|g| g.unit.kind == UnitKind::Steward)
            .map(|g| g.unit.id)
            .next()
    });
    if let Some(id) = held {
        w.issue_ungarrison(PlayerId(0), town_center, Some(id))
            .unwrap();
    }
    let id = w.units().find(|u| u.kind == UnitKind::Steward).unwrap().id;
    let settings = crate::StewardSettings {
        training: false,
        ..crate::StewardSettings::default()
    };
    w.issue_steward_settings(PlayerId(0), id, settings).unwrap();
    id
}
