use super::*;
use crate::blackboard::Blackboard;
use crate::tests::fake::{FakeWorld, base, with_context};

/// 70 wood a minute is the work of five woodcutters.
#[test]
fn a_wood_bill_puts_the_villagers_that_pay_it_on_wood() {
    let (units, buildings) = base(50);
    let shares = |wood_upkeep_per_minute| {
        let mut world = FakeWorld::new(units.clone(), buildings.clone());
        let castle = with_age(eco(900, 900, 500, 51, 140), Age::Castle, &[Tech::Loom]);
        world.economy = Some(Economy {
            wood_upkeep_per_minute,
            ..castle
        });
        with_context(
            &world,
            &[],
            &mut Blackboard::default(),
            &Config::default(),
            |ctx| crate::play::economy::shares(ctx),
        )
        .0
    };
    let (free, billed) = (shares(0), shares(70));
    // Food, wood, gold, stone.
    assert!(
        (billed[1] - free[1] - 0.1).abs() < 0.001,
        "{free:?} {billed:?}"
    );
    let sum = |shares: [f64; 4]| shares.iter().sum::<f64>();
    assert!((sum(billed) - sum(free)).abs() < 1e-9);
    // The others give in proportion, so none of them is emptied for it.
    for other in [0, 2] {
        assert!(billed[other] > 0.8 * free[other], "{free:?} {billed:?}");
    }
    // A bill beyond any realm's means leaves the other work standing.
    let ruinous = shares(100_000);
    assert!((ruinous[1] - free[1] - 0.25).abs() < 0.001, "{ruinous:?}");
}
