use super::*;
use crate::{BuildingKind, DiplomaticStance};
use aoe_core::{Tick, TileRect};

#[test]
fn opted_in_allies_can_win_with_split_relics_and_breaking_the_alliance_cancels_the_clock() {
    let (mut world, monk, relic, monastery) = super::lifecycle_tests::setup();
    let first = PlayerId(0);
    let second = PlayerId(1);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let other_monk = world
        .spawn_kind(second, UnitKind::Monk, at(84, 82))
        .unwrap();
    let other_relic = world.allocate_entity_id().unwrap();
    world.relics.ground.insert(other_relic, at(85, 82));
    let other_monastery = world
        .insert_building(
            second,
            BuildingKind::Monastery,
            TileRect::from_xywh(89, 81, 3, 3),
            true,
        )
        .unwrap();
    for (owner, carrier, relic, monastery) in [
        (first, monk, relic, monastery),
        (second, other_monk, other_relic, other_monastery),
    ] {
        world.issue_pickup_relic(owner, carrier, relic).unwrap();
        super::lifecycle_tests::until(&mut world, |w| w.carried_relic(carrier) == Some(relic));
        world
            .issue_deposit_relic(owner, carrier, monastery)
            .unwrap();
        super::lifecycle_tests::until(&mut world, |w| w.monastery_relic_count(monastery) == 1);
    }
    world.enable_relic_victory();
    world
        .set_diplomatic_stance(first, second, DiplomaticStance::Ally)
        .unwrap();
    world.set_allied_victory(first, true).unwrap();
    assert_eq!(world.relic_victory(), None);
    world.set_allied_victory(second, true).unwrap();
    assert!(matches!(
        world.relic_victory(),
        Some(RelicVictory::Holding { .. })
    ));
    world.set_allied_victory(second, false).unwrap();
    assert_eq!(world.relic_victory(), None);
    world.set_allied_victory(second, true).unwrap();
    world
        .set_diplomatic_stance(second, first, DiplomaticStance::Enemy)
        .unwrap();
    assert_eq!(world.relic_victory(), None);
    world
        .set_diplomatic_stance(second, first, DiplomaticStance::Ally)
        .unwrap();
    let Some(RelicVictory::Holding { deadline, .. }) = world.relic_victory() else {
        panic!("the allied countdown should restart");
    };
    world.tick = Tick(deadline.0 - 1);
    world.advance();
    assert_eq!(world.relic_victors(), vec![first, second]);
    let save = world.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(world.config()).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    assert_eq!(loaded.relic_victors(), vec![first, second]);
}

#[test]
fn a_single_relic_holder_shares_the_result_only_with_direct_opted_in_allies() {
    let (mut world, monk, relic, monastery) = super::lifecycle_tests::setup();
    let holder = PlayerId(0);
    let ally = PlayerId(1);
    let opt_out = PlayerId(2);
    let ally_of_ally = PlayerId(3);
    for (seat, x) in [(ally, 76), (opt_out, 89), (ally_of_ally, 100)] {
        world
            .insert_building(
                seat,
                BuildingKind::TownCenter,
                TileRect::from_xywh(x, 90, 4, 4),
                true,
            )
            .unwrap();
    }
    world
        .set_diplomatic_stance(holder, ally, DiplomaticStance::Ally)
        .unwrap();
    world
        .set_diplomatic_stance(holder, opt_out, DiplomaticStance::Ally)
        .unwrap();
    world
        .set_diplomatic_stance(ally, ally_of_ally, DiplomaticStance::Ally)
        .unwrap();
    for seat in [holder, ally, ally_of_ally] {
        world.set_allied_victory(seat, true).unwrap();
    }
    world.enable_relic_victory();
    world.issue_pickup_relic(holder, monk, relic).unwrap();
    super::lifecycle_tests::until(&mut world, |w| w.carried_relic(monk) == Some(relic));
    world.issue_deposit_relic(holder, monk, monastery).unwrap();
    super::lifecycle_tests::until(&mut world, |w| w.monastery_relic_count(monastery) == 1);
    let Some(RelicVictory::Holding { deadline, .. }) = world.relic_victory() else {
        panic!("the relic holder should start a countdown");
    };
    world.tick = Tick(deadline.0 - 1);
    world.advance();
    assert_eq!(world.relic_victors(), vec![holder, ally]);
}
