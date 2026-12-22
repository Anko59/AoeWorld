//! A forest edge, a wall or an old mill can cut through every regular plot of
//! a town and still leave room for a field one tile further on (#2434).
use super::*;

/// Walls through every regular plot of a depot whose corner is at `x`, `y`.
/// The ground outside them stays free.
fn fence(w: &mut GameWorld, x: i32, y: i32) {
    for tx in x - 1..=x + 4 {
        for ty in y - 1..=y + 4 {
            if (x..x + 4).contains(&tx) && (y..y + 4).contains(&ty) {
                continue;
            }
            w.insert_building(
                PlayerId(0),
                BuildingKind::PalisadeWall,
                aoe_core::TileRect::from_xywh(tx, ty, 1, 1),
                true,
            )
            .unwrap();
        }
    }
}

/// Two farmers without a field; wood for fields but not for another mill.
fn fenced() -> (GameWorld, EntityId, Vec<EntityId>) {
    let (mut w, steward, workers) = farmland(2);
    fence(&mut w, 90, 90);
    fence(&mut w, 105, 105);
    let stock = &mut w.economy.players.get_mut(&PlayerId(0)).unwrap().stockpile;
    stock.food = 0;
    stock.wood = BuildingKind::Mill.rules().cost.wood - 1;
    (w, steward, workers)
}

fn fields(w: &GameWorld) -> usize {
    w.player_buildings_of(PlayerId(0), BuildingKind::Farm)
        .count()
}

#[test]
fn a_farm_fits_beside_a_depot_whose_regular_plots_are_all_cut() {
    let (mut w, _, workers) = fenced();
    super::super::manager::pass(&mut w);
    assert_eq!(
        fields(&w),
        1,
        "one field for the wood in store: {}",
        farming_diagnostics(&w, &workers)
    );
}

#[test]
fn a_field_may_be_sown_where_its_owners_soldiers_stand() {
    let (mut w, _, workers) = fenced();
    for corner in [90, 105] {
        for x in (corner - 8..corner + 12).step_by(3) {
            for y in (corner - 8..corner + 12).step_by(3) {
                // Every plot of four by four tiles holds a soldier.
                let _ = w.spawn_kind(PlayerId(0), UnitKind::Militia, at(x, y));
            }
        }
    }
    super::super::manager::pass(&mut w);
    assert_eq!(fields(&w), 1, "{}", farming_diagnostics(&w, &workers));
}
