//! `ai/tests/test_imperial.py`: when the AI saves for the Imperial Age, what it
//! raises and researches, and that Castle Age capabilities keep working in it.
use aoe_sdk::{Age, BuildingKind, Tech, UnitKind};

use super::{eco, play, trains, with_age};
use crate::brain::Brain;
use crate::config::Config;
use crate::tests::fake::{FakeWorld, base, building, unit_of};
use crate::view::{Building, Economy, Unit};

const CASTLE: [Tech; 3] = [Tech::Loom, Tech::FeudalAge, Tech::CastleAge];

fn army(count: u32, kind: UnitKind) -> Vec<Unit> {
    (0..count)
        .map(|i| unit_of(300 + i, kind, (60, 60)))
        .collect()
}

fn castle_base(villagers: u32, soldiers: u32) -> (Vec<Unit>, Vec<Building>) {
    let (mut units, mut buildings) = base(villagers);
    units.extend(army(soldiers, UnitKind::Spearman));
    buildings.extend([
        building(600, BuildingKind::Barracks, (60, 50)),
        building(601, BuildingKind::ArcheryRange, (64, 50)),
        building(602, BuildingKind::Blacksmith, (68, 50)),
        building(603, BuildingKind::Stable, (72, 50)),
    ]);
    (units, buildings)
}

fn castle_economy() -> Economy {
    with_age(eco(1500, 900, 1200, 70, 120), Age::Castle, &CASTLE)
}

fn world(base: (Vec<Unit>, Vec<Building>), economy: Economy) -> FakeWorld {
    let mut world = FakeWorld::new(base.0, base.1);
    world.economy = Some(economy);
    world
}

#[test]
fn test_imperial_army_trains_the_newest_identity_of_every_line() {
    let (units, buildings) = castle_base(40, 0);
    let researched: Vec<Tech> = Tech::ALL.to_vec();
    let w = world(
        (units, buildings),
        with_age(castle_economy(), Age::Imperial, &researched),
    );
    // Give these three lines the largest shares of the mix.
    let config = Config {
        army_mix: vec![(UnitKind::Archer, 3.0), (UnitKind::Spearman, 3.0)],
        castle_knight_weight: 3.0,
        ..Config::default()
    };
    let mut brain = Brain::new(config);
    let seat = play(&w, &mut brain, &[]);
    let trained = trains(&seat);
    assert!(
        trained.contains(&(601, UnitKind::Arbalester)),
        "{trained:?}"
    );
    assert!(
        trained.contains(&(600, UnitKind::Halberdier)),
        "{trained:?}"
    );
    assert!(trained.contains(&(603, UnitKind::Paladin)), "{trained:?}");
}

#[test]
fn an_upgrade_out_of_reach_does_not_stop_the_recruits() {
    // Food for many Spearmen, no gold and none coming in: the Pikeman upgrade
    // cannot be bought for a long time.
    let recruits = |deliveries: [u64; 4]| {
        let mut economy = with_age(eco(3_000, 900, 0, 46, 120), Age::Castle, &CASTLE);
        economy.recent_deliveries = deliveries;
        let w = world(castle_base(40, 6), economy);
        trains(&play(&w, &mut Brain::new(Config::default()), &[]))
    };
    let barracks = (600, UnitKind::Spearman);
    assert!(!recruits([10_000; 4]).contains(&barracks));
    assert!(recruits([0; 4]).contains(&barracks));
}
