use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

const BARRACKS: i32 = BuildingKind::Barracks as i32;
const WALL: i32 = BuildingKind::StoneWall as i32;
const GATE: i32 = BuildingKind::StoneGate as i32;

/// The plan after one step that must be taken.
fn step(sites: &[i32], step: u32, values: &[i32]) -> Vec<i32> {
    let answer = camp_edit(sites, step, values);
    assert_eq!(answer[0], 0, "step {step} with {values:?}");
    answer[1..].to_vec()
}

#[wasm_bindgen_test]
fn the_page_lays_out_moves_and_takes_away_buildings_of_a_camp() {
    let one = step(&[], 0, &[BARRACKS, 0, 0]);
    assert_eq!(one, [BARRACKS, 0, 0, 0]);
    let taken = camp_edit(&one, 0, &[BARRACKS, 2, 2]);
    assert_eq!(
        taken,
        [2, BARRACKS, 0, 0, 0],
        "refused, and nothing changed"
    );
    assert_eq!(step(&one, 3, &[1, 1, 5, 0]), [BARRACKS, 5, 0, 0]);
    assert!(step(&one, 2, &[2, 2]).is_empty());
    assert_eq!(camp_edit(&one, 2, &[9, 9])[0], 5);
    assert_eq!(camp_edit(&one, 4, &[1, 1])[0], 5, "only a gate turns");
}

#[wasm_bindgen_test]
fn a_gate_dropped_on_a_drawn_wall_takes_its_place_and_follows_it() {
    let wall = step(&[], 1, &[WALL, 0, 0, 0, 9]);
    assert_eq!(wall.len(), 4 * 10);
    let gated = step(&wall, 0, &[GATE, 0, 3]);
    assert_eq!(gated.len(), 4 * 7);
    assert_eq!(gated[4 * 6..], [GATE, 0, 3, 1]);
}

#[wasm_bindgen_test]
fn the_default_camp_is_a_camp_a_player_could_have_saved() {
    for count in [1, 10, 100] {
        let camp = Camp {
            name: "War camp".into(),
            sites: read(&camp_default(count)),
        };
        assert_eq!(camp.sites.len(), 2 * count);
        assert!(camp.valid(shape), "{count}");
    }
}

#[wasm_bindgen_test]
fn the_default_camp_can_be_saved_without_a_stable_in_the_tree() {
    use crate::building_ui::content;
    use aoe_simulation as sim;
    let mut profile = sim::civilisation::CivilisationRules::new(1);
    profile.set_building_available(sim::BuildingKind::Stable, false);
    let menu = sim::BrowserContent::decode(&sim::browser_content_for(Some(&profile))).unwrap();
    let old = content::replace_seat_rules(Some(std::sync::Arc::new(menu)));
    let camp = Camp {
        name: "Camp".into(),
        sites: read(&camp_default(8)),
    };
    let valid = camp.valid(shape);
    content::replace_seat_rules(old);
    assert!(valid);
    assert_eq!(camp.sites.len(), 16);
    assert!(
        camp.sites
            .iter()
            .all(|s| s.kind != BuildingKind::Stable as u8)
    );
}

#[wasm_bindgen_test]
fn the_page_is_told_the_free_tiles_and_where_units_pass() {
    let house = BuildingKind::House as i32;
    let farm = BuildingKind::Farm as i32;
    let [side, _] = compound::size(BuildingKind::Barracks);
    let gaps = |other: [i32; 4]| camp_gaps(&other, &[BARRACKS, 0, 0, 0]);
    let open = gaps([house, side + 2, 0, 0]);
    assert_eq!(open.len(), 6);
    assert_eq!(open[4..], [2, 1]);
    assert_eq!(gaps([house, side, 0, 0])[4..], [0, 0]);
    assert_eq!(gaps([farm, side, 0, 0])[4..], [0, 1], "units cross a farm");
}
