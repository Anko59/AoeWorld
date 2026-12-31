use super::{FIRST, SECOND, at, world};
use crate::{BuildingKind, DamageKind, Stockpile, UnitKind};
use aoe_core::{EntityId, Formation, PlayerId, TileCoord, TileRect};

/// A conquered building asks the winner's Stewards alone whether it lies in
/// their domains, and the winner's list of buildings is the walk over all.
#[test]
fn a_fallen_realms_buildings_are_shown_to_the_winners_stewards_only() {
    let mut world = world();
    let third = PlayerId(2);
    let house = world
        .insert_building(
            SECOND,
            BuildingKind::House,
            TileRect::from_xywh(200, 40, 2, 2),
            true,
        )
        .unwrap();
    let [near, far, captured, foreign, foreign_far] = [
        (FIRST, at(198, 44)),
        (FIRST, at(40, 200)),
        (SECOND, at(196, 38)),
        (third, at(202, 44)),
        (third, at(60, 200)),
    ]
    .map(|(owner, spot)| world.spawn_kind(owner, UnitKind::Steward, spot).unwrap());
    assert!(!world.steward_knows(near, house));
    let fallen = world.player_building_ids(SECOND);
    assert_eq!(fallen.len(), 2, "the Town Center and the House");

    let before = world.economy.tick_work.steward_homes_read;
    world.transfer_conquered_assets(SECOND, FIRST, &mut Vec::new());
    let read = world.economy.tick_work.steward_homes_read - before;
    assert_eq!(read, 3 * fallen.len(), "three of the domains are FIRST's");
    for (steward, knows) in [
        (near, true),
        (far, false),
        (captured, true),
        (foreign, false),
        (foreign_far, false),
    ] {
        assert_eq!(world.steward_knows(steward, house), knows, "{steward:?}");
    }
    for player in [FIRST, SECOND, third] {
        let walked: Vec<_> = world
            .buildings()
            .filter(|building| building.player == player)
            .map(|building| building.id)
            .collect();
        assert_eq!(world.player_building_ids(player), walked, "{player:?}");
    }
}

/// The groups of a fallen realm end in one go. The world is the same, then
/// and later, as when its soldiers left them one at a time, and the groups of
/// the other players march on.
#[test]
fn a_fallen_realm_leaves_its_groups_at_once() {
    let third = PlayerId(2);
    let fall = |one_at_a_time: bool| {
        let mut world = world();
        let mut armies = Vec::new();
        for (owner, y) in [(SECOND, 80), (third, 120), (SECOND, 100), (FIRST, 160)] {
            let ids: Vec<_> = (0..12)
                .map(|n| {
                    world
                        .spawn_militia(owner, at(150 + n % 4, y + n / 4))
                        .unwrap()
                })
                .collect();
            world
                .issue_formation_move(owner, &ids, Formation::Line, at(90, y), false, false)
                .unwrap();
            armies.push(ids);
        }
        for _ in 0..40 {
            world.advance();
        }
        let grouped = |world: &crate::GameWorld, army: &[EntityId]| {
            army.iter().all(|&id| world.formation(id).is_some())
        };
        assert!(armies.iter().all(|army| grouped(&world, army)));
        if one_at_a_time {
            for &id in armies[0].iter().chain(&armies[2]) {
                world.leave_group(id);
            }
        }
        let before = world.economy.tick_work.group_members_rewritten;
        let mut changed = Vec::new();
        world.transfer_conquered_assets(SECOND, FIRST, &mut changed);
        let rewritten = world.economy.tick_work.group_members_rewritten - before;
        assert_eq!(rewritten, 0, "nobody is left in the realm's groups");
        assert!(grouped(&world, &armies[1]) && grouped(&world, &armies[3]));
        let fallen = world.canonical_hash_hex();
        for _ in 0..40 {
            world.advance();
        }
        (changed, fallen, world.canonical_hash_hex())
    };
    assert_eq!(fall(false), fall(true));
}

#[test]
fn conquest_of_a_conqueror_transfers_both_armies_in_the_same_tick() {
    let mut world = world();
    let third = PlayerId(2);
    let third_home = world
        .place_town_center(third, TileCoord::new(110, 100))
        .unwrap();
    world.set_diplomacy_ai_seats(&[SECOND, third]);
    let king = world
        .spawn_kind(third, UnitKind::King, at(109, 100))
        .unwrap();
    world.issue_garrison(third, king, third_home).unwrap();
    world.advance();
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
    assert!(world.has_met(SECOND, FIRST) && world.has_met(FIRST, SECOND));
    assert_eq!(world.surrendered_to(SECOND), Some(third));
    assert_eq!(
        world.surrendered_to(third),
        Some(FIRST),
        "a newly inherited army cannot save a realm with no seats"
    );
    assert_eq!(world.unit(conqueror).unwrap().player, FIRST);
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
    let castle = world
        .insert_building(
            SECOND,
            BuildingKind::Castle,
            TileRect::from_xywh(210, 80, 4, 4),
            true,
        )
        .unwrap();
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
    assert_eq!(world.surrendered_to(SECOND), None);
    lethal_hit(&mut world, (attacker, FIRST), castle);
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
fn a_surrendered_allys_team_bonus_ends_with_the_alliance() {
    use crate::civilisation::CivilisationRules;
    use aoe_core::{Seed, WorldConfig};
    let mut world = crate::GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let third = PlayerId(2);
    // Rules are accepted only before the seat owns anything.
    let mut rules = CivilisationRules::new(8);
    rules.set_team_sight(UnitKind::Knight, 2);
    world.set_civilisation_rules(SECOND, rules).unwrap();
    let mut homes = Vec::new();
    for (player, x, y) in [(FIRST, 30, 30), (SECOND, 190, 30), (third, 110, 100)] {
        let rect = TileRect::from_xywh(x, y, 4, 4);
        homes.push(
            world
                .insert_building(player, BuildingKind::TownCenter, rect, true)
                .unwrap(),
        );
    }
    world.set_diplomacy_ai_seats(&[SECOND]);
    world
        .set_diplomatic_stance(FIRST, SECOND, crate::DiplomaticStance::Ally)
        .unwrap();
    assert_eq!(world.team_sight(FIRST, UnitKind::Knight, 4), 6);
    let attacker = world.spawn_militia(third, at(180, 40)).unwrap();
    lethal_hit(&mut world, (attacker, third), homes[1]);
    world.advance();
    assert_eq!(world.surrendered_to(SECOND), Some(third));
    assert_eq!(world.team_sight(FIRST, UnitKind::Knight, 4), 4);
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
    assert!(matches!(
        world.diplomacy_log(FIRST).last().unwrap().message,
        DiplomacyMessage::Conquest(aoe_core::ConquestEvent {
            kind: aoe_core::ConquestKind::KingdomTaken,
            ..
        })
    ));
}

#[test]
fn a_captured_castles_vassal_serves_the_winner() {
    let mut world = world();
    let castle = world
        .insert_building(
            SECOND,
            BuildingKind::Castle,
            TileRect::from_xywh(200, 60, 4, 4),
            true,
        )
        .unwrap();
    let vassal = world
        .spawn_kind(SECOND, UnitKind::Vassal, at(206, 62))
        .unwrap();
    world.issue_garrison(SECOND, vassal, castle).unwrap();
    for _ in 0..200 {
        world.advance();
    }
    assert!(world.vassal_status(vassal).is_some(), "he took his seat");
    world.transfer_conquered_assets(SECOND, FIRST, &mut Vec::new());
    assert_eq!(world.building(castle).unwrap().player, FIRST);
    assert!(
        world
            .issue_vassal_settings(FIRST, vassal, crate::VassalSettings::new(60, 40, 50))
            .is_ok(),
        "the winner cannot command him"
    );
}

#[test]
fn the_kingdom_changes_colours_in_place_and_leaves_the_dead_with_their_owner() {
    use crate::TileVisibility;
    let mut game = world();
    let tile = TileCoord::new(95, 175);
    let mut formation = Vec::new();
    for x in 95..123 {
        formation.push(game.spawn_militia(SECOND, at(x, 175)).unwrap());
    }
    let fallen = game.spawn_militia(SECOND, at(130, 176)).unwrap();
    game.kill_unit(game.lookup[&fallen]);
    let first = formation[0];
    let last = *formation.last().unwrap();
    let slot = game.lookup[&first];
    let bucket = game.units[slot].bucket;
    let cell = game.units[slot].wildlife_slot;
    assert_eq!(game.visibility(FIRST, tile), TileVisibility::Unexplored);
    assert_eq!(game.visibility(SECOND, tile), TileVisibility::Visible);
    let mut changes = Vec::new();
    game.transfer_conquered_assets(SECOND, FIRST, &mut changes);
    assert_eq!(game.lookup[&first], slot);
    assert_eq!(game.units[slot].wildlife_slot, cell);
    assert_eq!(game.lookup.bucket_owner(last), FIRST);
    assert_eq!(game.lookup.bucket_owner(fallen), SECOND);
    assert_eq!(
        game.units.matching(SECOND, |_| true),
        vec![game.lookup[&fallen]]
    );
    assert_eq!(game.units.matching(FIRST, |_| true).len(), formation.len());
    assert_eq!(game.visibility(FIRST, tile), TileVisibility::Visible);
    assert_eq!(game.visibility(SECOND, tile), TileVisibility::Explored);
    assert_eq!(
        game.chunks.presence.players(bucket).collect::<Vec<_>>(),
        vec![FIRST]
    );
    assert_eq!(changes, formation);
    assert_eq!(
        game.unit_census()[&FIRST][UnitKind::Militia as usize] as usize,
        formation.len()
    );
    assert!(game.issue_move(last, at(130, 180)).is_ok());
    game.advance();
}

#[test]
fn the_inherited_army_watches_for_the_winners_enemies() {
    use aoe_core::DiplomaticStance;
    let mut game = world();
    let third = PlayerId(2);
    game.place_town_center(third, TileCoord::new(100, 30))
        .unwrap();
    game.set_diplomatic_stance(SECOND, third, DiplomaticStance::Neutral)
        .unwrap();
    let stranger = game.spawn_militia(third, at(110, 150)).unwrap();
    let near = game.spawn_militia(SECOND, at(111, 150)).unwrap();
    let distant = game.spawn_militia(SECOND, at(52, 150)).unwrap();
    assert!(game.combat.quiet.resting(near));
    assert!(game.combat.quiet.resting(distant));
    game.transfer_conquered_assets(SECOND, FIRST, &mut Vec::new());
    assert!(!game.combat.quiet.resting(near));
    assert!(game.combat.quiet.resting(distant));
    // Idle acquisition is phased by unit id over one game second.
    for _ in 0..game.config.ticks(20) {
        game.advance();
    }
    assert_eq!(game.unit(near).unwrap().attack_target, Some(stranger));
    game.spawn_militia(third, at(53, 150)).unwrap();
    assert!(!game.combat.quiet.resting(distant));
}

#[test]
fn a_conquered_engineer_no_longer_waits_for_the_losers_captain() {
    let mut game = world();
    let worker = game
        .spawn_kind(SECOND, UnitKind::Engineer, at(110, 150))
        .unwrap();
    let captain = game
        .spawn_kind(SECOND, UnitKind::Captain, at(111, 150))
        .unwrap();
    assert_eq!(game.captain_controller(worker), Some(captain));
    game.kill_unit(game.lookup[&captain]);
    assert!(game.awaiting_captain(worker));
    game.transfer_conquered_assets(SECOND, FIRST, &mut Vec::new());
    let saved = game.snapshot([0; 32]).unwrap();
    let mut loaded = crate::GameWorld::new(game.config).unwrap();
    loaded.restore_snapshot(&saved, [0; 32], &|| false).unwrap();
    assert_eq!(loaded.unit(worker).unwrap().player, FIRST);
    assert!(!loaded.awaiting_captain(worker));
    assert!(loaded.economy.captains.vacancies.is_empty());
}

#[test]
fn a_won_captain_keeps_his_share_of_health_among_stronger_captains() {
    let mut game = world();
    let captain = game
        .spawn_kind(SECOND, UnitKind::Captain, at(111, 150))
        .unwrap();
    // A type twice as tough as the winner's, at half health.
    let index = game.lookup[&captain];
    let full = game.units[index].state.max_hp;
    game.units[index].state.max_hp = 2 * full;
    game.units[index].state.hp = full;
    game.transfer_conquered_assets(SECOND, FIRST, &mut Vec::new());
    let won = game.unit(captain).unwrap();
    assert_eq!(won.player, FIRST);
    assert_eq!((won.hp, won.max_hp), (full / 2, full));
}

#[test]
fn a_conquest_takes_no_deserter_with_it() {
    let mut world = world();
    let [stays, leaves] = [60, 62].map(|x| {
        world
            .spawn_kind(SECOND, UnitKind::Militia, at(x, 60))
            .unwrap()
    });
    world.enter_desertion(leaves, crate::Facing::South);
    world.transfer_conquered_assets(SECOND, FIRST, &mut Vec::new());
    assert_eq!(world.unit(stays).unwrap().player, FIRST);
    assert_eq!(world.unit(leaves).unwrap().player, SECOND);
    let soldiers = world.unit_census()[&FIRST][UnitKind::Militia as usize];
    assert_eq!(soldiers, 1);
    assert_eq!(world.food_upkeep(SECOND).0, 0);
}
