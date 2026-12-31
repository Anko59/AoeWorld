//! What one farmer beside its Mill brings in per game minute at each age,
//! measured in the field with that age's usual research.
use super::*;
use crate::Tech;

const MINUTES: u32 = 10;

fn food_per_minute(research: &[Tech]) -> f64 {
    let (mut world, _, _, farm) = mill_and_farm();
    // The field stands before the research: its rate has to follow the age.
    finish(&mut world, farm, 700);
    for &tech in research {
        world.complete_research(PlayerId(0), tech, &mut Vec::new());
    }
    world.building_mut(farm).unwrap().food_remaining = Some(60_000);
    let minute = 60 * world.config().tick_hz;
    advance(&mut world, minute);
    let before = stock(&world).0;
    advance(&mut world, MINUTES * minute);
    f64::from(stock(&world).0 - before) / f64::from(MINUTES)
}

#[test]
fn late_farmers_bring_about_thirty_percent_less() {
    let mut research = vec![];
    let dark = food_per_minute(&research);
    research.extend([Tech::FeudalAge, Tech::Wheelbarrow, Tech::HorseCollar]);
    let feudal = food_per_minute(&research);
    research.extend([Tech::CastleAge, Tech::HandCart, Tech::HeavyPlow]);
    let castle = food_per_minute(&research);
    research.extend([Tech::ImperialAge, Tech::CropRotation]);
    let imperial = food_per_minute(&research);
    println!("food per farmer per minute: {dark} {feudal} {castle} {imperial}");
    assert!(
        (20.0..=25.0).contains(&dark),
        "{dark} {feudal} {castle} {imperial}"
    );
    assert!(
        (20.0..=25.0).contains(&feudal),
        "{dark} {feudal} {castle} {imperial}"
    );
    assert!(
        (0.82..=0.89).contains(&(castle / feudal)),
        "{dark} {feudal} {castle} {imperial}"
    );
    assert!(
        (0.66..=0.75).contains(&(imperial / feudal)),
        "{dark} {feudal} {castle} {imperial}"
    );
}
