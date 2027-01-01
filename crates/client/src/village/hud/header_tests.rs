use super::{food_lasts, income};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn details_use_the_selected_units_period_sight_and_class_bonus() {
    use aoe_simulation::{UnitKind, unit_combat};
    let stats = *unit_combat(UnitKind::Spearman);
    let mut header = [0.0; super::LEN];
    super::combat(&mut header, stats.attack, stats);
    assert_eq!(header[23], f64::from(stats.attack));
    assert_eq!(
        header[24],
        f64::from(stats.attack_period_centiseconds) / 100.0
    );
    assert_eq!(header[25], f64::from(stats.los));
    assert!(header[26] > header[27]);
}

#[wasm_bindgen_test]
fn income_per_minute_is_listed_wood_food_gold_stone() {
    // Food 10, wood 20, gold 30, stone 40 delivered in the last minute.
    assert_eq!(income([10, 20, 30, 40]), [20.0, 10.0, 30.0, 40.0]);
    assert_eq!(income([0; 4]), [0.0; 4]);
}

#[wasm_bindgen_test]
fn food_lasts_only_while_the_army_eats_more_than_comes_in() {
    assert_eq!(food_lasts(600.0, 80.0, 20.0), Some(10.0));
    assert_eq!(food_lasts(0.0, 80.0, 20.0), Some(0.0));
    assert_eq!(food_lasts(600.0, 20.0, 20.0), None);
    assert_eq!(food_lasts(600.0, 0.0, 0.0), None);
    assert_eq!(food_lasts(1_440.0, 1.0, 0.0), None, "a day is long enough");
}

#[wasm_bindgen_test]
fn scout_line_details_include_monk_bonus() {
    use aoe_simulation::{UnitKind, unit_combat};
    for (kind, bonus) in [
        (UnitKind::Scout, 6.0),
        (UnitKind::LightCavalry, 10.0),
        (UnitKind::Hussar, 12.0),
    ] {
        let stats = *unit_combat(kind);
        let mut header = [0.0; super::LEN];
        super::combat(&mut header, stats.attack, stats);
        assert_eq!(
            header[26..super::COMBAT_END].last(),
            Some(&bonus),
            "{kind:?}"
        );
    }
}

#[wasm_bindgen_test]
fn selected_farmer_uses_the_active_seats_capacity() -> Result<(), wasm_bindgen::JsValue> {
    use crate::building_ui::content;
    let mut seat = aoe_simulation::BrowserContent::decode(&aoe_simulation::browser_content())?;
    let row = &mut seat.techs[aoe_simulation::Tech::HeavyPlow as usize];
    row.fish_carry = 9;
    row.farmer_carry = 3;
    row.capacity_permyriad = 15_000;
    let mask = aoe_simulation::Tech::HeavyPlow.bit();
    let old = content::replace_seat_rules(Some(std::sync::Arc::new(seat)));
    let capacity = super::carry_capacity(true, mask, true);
    let local = super::fishing_capacity(true, mask);
    let foreign = super::fishing_capacity(false, mask);
    content::replace_seat_rules(old);
    assert_eq!(capacity, 18);
    assert_eq!((local, foreign), (24, 15));
    Ok(())
}
