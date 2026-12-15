use super::{FIRST, SECOND, at, world};
use crate::{BuildingKind, DamageKind, Stockpile};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};

#[test]
fn a_conquest_uses_the_current_army_after_another_transfer_in_the_same_tick() {
    let mut world = world();
    let third = PlayerId(2);
    let third_home = world
        .place_town_center(third, TileCoord::new(110, 100))
        .unwrap();
    world.set_diplomacy_ai_seats(&[SECOND, third]);
    let second_home = world
        .player_buildings_of(SECOND, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let attacker = world.spawn_militia(FIRST, at(110, 93)).unwrap();
    let conqueror = world.spawn_militia(third, at(190, 46)).unwrap();
    for (owner, x) in [(SECOND, 195), (third, 110)] {
        for y in 80..83 {
            world.spawn_militia(owner, at(x, y)).unwrap();
        }
    }
    world.resolve_hit(
        (conqueror, third),
        second_home,
        10_000,
        0,
        DamageKind::Melee,
        &mut Vec::new(),
    );
    world.resolve_hit(
        (attacker, FIRST),
        third_home,
        10_000,
        0,
        DamageKind::Melee,
        &mut Vec::new(),
    );
    world.advance();
    assert_eq!(world.surrendered_to(SECOND), Some(third));
    assert_eq!(
        world.surrendered_to(third),
        None,
        "the second candidate just acquired three more soldiers"
    );
}

#[test]
fn destroying_a_replacement_foundation_does_not_steal_conquest_credit() {
    let mut world = world();
    let rival = PlayerId(2);
    world
        .place_town_center(rival, TileCoord::new(110, 100))
        .unwrap();
    world.set_diplomacy_ai_seats(&[SECOND]);
    let center = world
        .player_buildings_of(SECOND, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let attacker = world.spawn_militia(FIRST, at(180, 40)).unwrap();
    let rival_attacker = world.spawn_militia(rival, at(190, 46)).unwrap();
    let defenders: Vec<_> = (0..5)
        .map(|index| world.spawn_militia(SECOND, at(200 + index, 70)).unwrap())
        .collect();
    lethal_hit(&mut world, (attacker, FIRST), center);
    world.advance();
    assert_eq!(world.surrendered_to(SECOND), None);

    let foundation = world
        .insert_building(
            SECOND,
            BuildingKind::TownCenter,
            TileRect::from_xywh(195, 48, 4, 4),
            false,
        )
        .unwrap();
    world.start_foundation(foundation).unwrap();
    lethal_hit(&mut world, (rival_attacker, rival), foundation);
    assert!(world.building(foundation).is_none());
    lethal_hit(&mut world, (attacker, FIRST), defenders[0]);
    world.advance();
    assert_eq!(world.surrendered_to(SECOND), Some(FIRST));
}

#[test]
fn a_neutral_attacker_does_not_earn_conquest_credit() {
    let mut world = world();
    world.set_diplomacy_ai_seats(&[SECOND]);
    world
        .set_diplomatic_stance(FIRST, SECOND, crate::DiplomaticStance::Neutral)
        .unwrap();
    let center = world
        .player_buildings_of(SECOND, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let attacker = world.spawn_militia(FIRST, at(180, 40)).unwrap();
    lethal_hit(&mut world, (attacker, FIRST), center);
    assert!(world.building(center).is_none());
    world.advance();
    assert_eq!(world.surrendered_to(SECOND), None);
}

fn lethal_hit(game: &mut crate::GameWorld, source: (EntityId, PlayerId), target: EntityId) {
    game.resolve_hit(
        source,
        target,
        10_000,
        0,
        DamageKind::Melee,
        &mut Vec::new(),
    );
}

#[test]
fn losing_an_ai_town_center_transfers_survivors_and_stock_to_its_destroyer() {
    use aoe_core::DiplomacyMessage;
    let mut world = world();
    world.set_diplomacy_ai_seats(&[SECOND]);
    let center = world
        .player_buildings_of(SECOND, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let house = world
        .insert_building(
            SECOND,
            BuildingKind::House,
            TileRect::from_xywh(200, 40, 2, 2),
            true,
        )
        .unwrap();
    let survivor = world.spawn_militia(SECOND, at(194, 32)).unwrap();
    let steward = world
        .spawn_kind(SECOND, crate::UnitKind::Steward, at(196, 32))
        .unwrap();
    let abbot = world
        .spawn_kind(SECOND, crate::UnitKind::Abbot, at(197, 32))
        .unwrap();
    let attacker = world.spawn_militia(FIRST, at(189, 32)).unwrap();
    world
        .economy
        .players
        .get_mut(&SECOND)
        .unwrap()
        .stockpile
        .gold = 75;
    world.advance();
    assert_eq!(world.building(house).unwrap().player, SECOND);

    world.resolve_hit(
        (attacker, FIRST),
        center,
        10_000,
        0,
        DamageKind::Melee,
        &mut Vec::new(),
    );
    world.advance();
    assert_eq!(world.building(house).unwrap().player, FIRST);
    assert_eq!(world.unit(survivor).unwrap().player, FIRST);
    assert_eq!(world.unit(steward).unwrap().player, FIRST);
    assert_eq!(world.unit(abbot).unwrap().player, FIRST);
    assert_eq!(world.abbot_cards(FIRST).len(), 1);
    assert!(world.abbot_cards(SECOND).is_empty());
    let settings = world.steward_settings(steward).unwrap();
    assert!(
        world
            .issue_steward_settings(FIRST, steward, settings)
            .is_ok()
    );
    assert_eq!(world.player_economy(FIRST).unwrap().stockpile.gold, 75);
    assert_eq!(
        world.player_economy(SECOND).unwrap().stockpile,
        Stockpile::default()
    );
    assert_eq!(world.surrendered_to(SECOND), Some(FIRST));
    assert_eq!(
        world.diplomacy_log(FIRST).last().unwrap().message,
        DiplomacyMessage::Surrender
    );
}
