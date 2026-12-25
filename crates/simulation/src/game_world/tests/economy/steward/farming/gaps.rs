//! A forest edge, a wall or an old mill can cut through every regular plot of
//! a town and still leave room for a field one tile further on (#2434).
use super::*;

/// A post in the middle of every regular plot around a depot of `size` tiles
/// whose corner is at `x`, `y`. The ways between them stay open, and so does
/// the ground outside.
fn posts(w: &mut GameWorld, x: i32, y: i32, size: i32) {
    let [side, _] = w.building_footprint(PlayerId(0), BuildingKind::Farm);
    let last = (size + side - 1) / side;
    // The grid of plots stands evenly round the depot.
    let margin = (last * side - size) / 2;
    for column in -1..=last {
        for row in -1..=last {
            if (0..last).contains(&column) && (0..last).contains(&row) {
                continue;
            }
            let (px, py) = (
                x - margin + column * side + side / 2,
                y - margin + row * side + side / 2,
            );
            w.insert_building(
                PlayerId(0),
                BuildingKind::PalisadeWall,
                aoe_core::TileRect::from_xywh(px, py, 1, 1),
                true,
            )
            .unwrap();
        }
    }
}

/// Two farmers without a field; wood for fields but not for another mill.
fn cut_up() -> (GameWorld, EntityId, Vec<EntityId>) {
    let (mut w, steward, workers) = farmland(2);
    posts(&mut w, 90, 90, 4);
    posts(&mut w, 105, 105, 2);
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
    let (mut w, _, workers) = cut_up();
    super::super::manager::pass(&mut w);
    assert_eq!(
        fields(&w),
        1,
        "one field for the wood in store: {}",
        farming_diagnostics(&w, &workers)
    );
}

#[test]
fn a_new_mill_keeps_a_street_to_the_houses_around_it() {
    let player = PlayerId(0);
    let mut houses = Vec::new();
    // Each time a house stands wall to wall with the place chosen last.
    for _ in 0..3 {
        let (mut w, _, workers) = cut_up();
        for &house in &houses {
            w.insert_building(player, BuildingKind::House, house, true)
                .unwrap();
        }
        let stock = &mut w.economy.players.get_mut(&player).unwrap().stockpile;
        stock.wood = BuildingKind::Mill.rules().cost.wood;
        super::super::manager::pass(&mut w);
        let mill = w
            .player_buildings_of(player, BuildingKind::Mill)
            .find(|b| !b.is_complete())
            .unwrap_or_else(|| panic!("{}", farming_diagnostics(&w, &workers)))
            .footprint;
        assert!(!w.closes_street(player, BuildingKind::Mill, mill));
        houses.push(aoe_core::TileRect::from_xywh(mill.max.x, mill.min.y, 2, 2));
    }
}

#[test]
fn a_field_may_be_sown_where_its_owners_soldiers_stand() {
    let (mut w, _, workers) = cut_up();
    // Room for a hundred soldiers: a full town builds a House first.
    for n in 0..20 {
        let house = aoe_core::TileRect::from_xywh(10 + n * 3, 14, 2, 2);
        w.insert_building(PlayerId(0), BuildingKind::House, house, true)
            .unwrap();
    }
    for corner in [90, 105] {
        for x in (corner - 8..corner + 12).step_by(3) {
            for y in (corner - 8..corner + 12).step_by(3) {
                // Every plot of three by three tiles holds a soldier.
                let _ = w.spawn_kind(PlayerId(0), UnitKind::Militia, at(x, y));
            }
        }
    }
    super::super::manager::pass(&mut w);
    assert_eq!(fields(&w), 1, "{}", farming_diagnostics(&w, &workers));
}
