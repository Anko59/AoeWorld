use super::manager::{active, pass};
use super::*;
use crate::{STEWARD_RULES, StewardWait};

pub(super) fn farmers(w: &mut GameWorld, count: i32) -> Vec<EntityId> {
    (0..count)
        .map(|i| {
            let at = TileCoord::new(100 + 4 * (i % 10), 100 + 4 * (i / 10));
            let farm = w
                .insert_building(
                    PlayerId(0),
                    BuildingKind::Farm,
                    aoe_core::TileRect::from_xywh(at.x, at.y, 3, 3),
                    true,
                )
                .unwrap();
            let worker = w
                .spawn_villager(
                    PlayerId(0),
                    WorldPosition::from_tile_center(TileCoord::new(at.x + 3, at.y)).unwrap(),
                )
                .unwrap();
            w.issue_farm(PlayerId(0), worker, farm).unwrap();
            worker
        })
        .collect()
}
fn managed(w: &GameWorld, steward: EntityId) -> usize {
    w.units()
        .filter(|u| w.steward_controller(u.id) == Some(steward))
        .count()
}
#[test]
fn villagers_beyond_the_limit_stay_unmanaged_and_a_manual_move_is_not_adopted() {
    let (mut w, _, steward) = active();
    let busy = farmers(&mut w, 60);
    let more: Vec<_> = (0..50)
        .map(|i| {
            w.spawn_villager(
                PlayerId(0),
                WorldPosition::from_tile_center(TileCoord::new(60 + i % 10, 120 + i / 10)).unwrap(),
            )
            .unwrap()
        })
        .collect();
    let walker = more[0];
    w.issue_move(
        walker,
        WorldPosition::from_tile_center(TileCoord::new(60, 150)).unwrap(),
    )
    .unwrap();
    advance(&mut w, 40);
    pass(&mut w);
    assert_eq!(
        w.steward_controller(walker),
        None,
        "manual order is respected"
    );
    assert!(managed(&w, steward) <= STEWARD_RULES.max_villagers);
    assert!(busy.iter().any(|id| w.steward_controller(*id).is_some()));
}

#[test]
fn status_names_what_blocks_growth() {
    let (mut w, _, steward) = active();
    super::manager::training_on(&mut w, steward);
    w.economy.players.get_mut(&PlayerId(0)).unwrap().stockpile = Stockpile::default();
    pass(&mut w);
    assert_eq!(w.steward_status(steward).unwrap().wait, StewardWait::Food);
}
