//! Water traffic uses ship radii and must continue in both directions.
use super::*;

#[test]
fn a_demolition_ship_can_close_to_hull_contact_from_out_of_range() {
    let mut w = coast();
    w.set_fog_disabled(true);
    let (_, water) = bank(&w);
    let demo = ship(&mut w, UnitKind::DemolitionShip, water, 0);
    let target = ship(
        &mut w,
        UnitKind::Galley,
        TileCoord::new(water.x + 10, water.y),
        1,
    );
    w.issue_attack(PlayerId(0), demo, target).unwrap();
    for _ in 0..500 {
        w.advance();
        if w.unit(demo).is_none_or(|u| u.hp == 0) {
            return;
        }
    }
    panic!("demolition ship never reached its one-tile hull contact range");
}
