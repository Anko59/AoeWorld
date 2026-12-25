//! Building effects: hit points, armour, towers, construction, training,
//! garrison healing and the Market.
use super::*;
#[test]
fn arrowslits_add_attack_by_tower_level() {
    let (mut w, _) = castle_player();
    let base = w
        .building_attack(PlayerId(0), BuildingKind::WatchTower)
        .unwrap()
        .attack;
    learn(&mut w, Tech::Arrowslits);
    assert_eq!(
        w.building_attack(PlayerId(0), BuildingKind::WatchTower)
            .unwrap()
            .attack,
        base + 1
    );
    learn(&mut w, Tech::GuardTower);
    assert_eq!(
        w.building_attack(PlayerId(0), BuildingKind::GuardTower)
            .unwrap()
            .attack,
        base + 2 + 2
    );
    learn(&mut w, Tech::Keep);
    assert_eq!(
        w.building_attack(PlayerId(0), BuildingKind::Keep)
            .unwrap()
            .attack,
        base + 3 + 3
    );
    let castle = w
        .building_attack(PlayerId(0), BuildingKind::Castle)
        .unwrap()
        .attack;
    assert_eq!(
        castle,
        crate::building_combat(BuildingKind::Castle)
            .attack
            .unwrap()
            .attack
    );
}

#[test]
fn heated_shot_adds_attack_against_ships_only() {
    let (mut w, _) = castle_player();
    // The flat fixture has no water: relabel a scout as a ship.
    let target = w
        .spawn_kind(PlayerId(1), UnitKind::Scout, tile(20, 20))
        .unwrap();
    let at = w.lookup[&target];
    w.units[at].state.kind = UnitKind::Galley;
    let villager = w
        .spawn_kind(PlayerId(1), UnitKind::Villager, tile(110, 110))
        .unwrap();
    assert_eq!(
        w.heated_shot_bonus(PlayerId(0), BuildingKind::WatchTower, 8, target),
        0
    );
    learn(&mut w, Tech::HeatedShot);
    assert_eq!(
        w.heated_shot_bonus(PlayerId(0), BuildingKind::WatchTower, 8, target),
        10
    );
    assert_eq!(
        w.heated_shot_bonus(PlayerId(0), BuildingKind::Castle, 8, target),
        4
    );
    assert_eq!(
        w.heated_shot_bonus(PlayerId(0), BuildingKind::Castle, 8, villager),
        0
    );
}

#[test]
fn treadmill_crane_builds_a_fifth_faster() {
    let (mut w, _) = castle_player();
    let plain = place_foundation(&mut w, 0);
    let total = w.building(plain).unwrap().work_total;
    learn(&mut w, Tech::TreadmillCrane);
    assert_eq!(w.building(plain).unwrap().work_total, total * 100 / 120);
    let fresh = place_foundation(&mut w, 1);
    assert_eq!(w.building(fresh).unwrap().work_total, total * 100 / 120);
}

fn place_foundation(w: &mut GameWorld, slot: i32) -> EntityId {
    w.insert_building(
        PlayerId(0),
        BuildingKind::Barracks,
        aoe_core::TileRect::from_xywh(120 + slot * 8, 150, 3, 3),
        false,
    )
    .unwrap()
}

#[test]
fn conscription_shortens_military_training_but_not_siege_or_villagers() {
    let (mut w, tc) = castle_player();
    let barracks = place(&mut w, BuildingKind::Barracks, 0);
    let workshop = place(&mut w, BuildingKind::SiegeWorkshop, 1);
    w.issue_train(PlayerId(0), barracks, UnitKind::Militia)
        .unwrap();
    let queued = w.building(barracks).unwrap().production_queue[0].total_ticks;
    learn(&mut w, Tech::Conscription);
    assert_eq!(
        w.building(barracks).unwrap().production_queue[0].total_ticks,
        queued * 100 / 133
    );
    w.issue_train(PlayerId(0), barracks, UnitKind::Militia)
        .unwrap();
    assert_eq!(
        w.building(barracks).unwrap().production_queue[1].total_ticks,
        queued * 100 / 133
    );
    w.issue_train(PlayerId(0), workshop, UnitKind::BatteringRam)
        .unwrap();
    let ram = crate::unit_combat(UnitKind::BatteringRam)
        .training
        .unwrap()
        .seconds;
    assert_eq!(
        w.building(workshop).unwrap().production_queue[0].total_ticks,
        u64::from(ram) * u64::from(w.config().tick_hz)
    );
    w.issue_train(PlayerId(0), tc, UnitKind::Villager).unwrap();
    assert_eq!(
        w.building(tc).unwrap().production_queue[0].total_ticks,
        u64::from(crate::VILLAGE_RULES.villager_training_seconds) * u64::from(w.config().tick_hz)
    );
}

/// Technologies change a realm among others as they would alone in the world,
/// and leave the buildings that stand between its own as they were.
#[test]
fn technologies_read_only_their_own_players_buildings() {
    const KINDS: [BuildingKind; 4] = [
        BuildingKind::House,
        BuildingKind::Barracks,
        BuildingKind::WatchTower,
        BuildingKind::Castle,
    ];
    const TECHS: [Tech; 8] = [
        Tech::TownWatch,
        Tech::Fletching,
        Tech::ManAtArms,
        Tech::Masonry,
        Tech::Conscription,
        Tech::TreadmillCrane,
        Tech::GuardTower,
        Tech::ImperialAge,
    ];
    let realms = |players: u16, techs: &[Tech]| {
        let (mut w, _) = castle_player();
        let mut barracks = None;
        for slot in 0..36_u16 {
            let owner = slot % 3;
            if owner >= players {
                continue;
            }
            let kind = KINDS[usize::from(slot / 3 % 4)];
            let (x, y) = (i32::from(slot % 6) * 8, i32::from(slot / 6) * 8);
            let (side, depth) = (kind.rules().side, kind.rules().depth);
            let ground = aoe_core::TileRect::from_xywh(110 + x, 110 + y, side, depth);
            // One building in five is still a foundation.
            let id = w
                .insert_building(PlayerId(owner), kind, ground, slot % 5 != 4)
                .unwrap();
            if owner == 0 && kind == BuildingKind::Barracks {
                barracks.get_or_insert(id);
            }
        }
        w.issue_train(PlayerId(0), barracks.unwrap(), UnitKind::Militia)
            .unwrap();
        for &tech in techs {
            learn(&mut w, tech);
        }
        w
    };
    // Ids differ between the worlds; everything else must not.
    let buildings = |w: &GameWorld, own: bool| -> Vec<crate::GameBuilding> {
        w.buildings()
            .filter(|b| (b.player == PlayerId(0)) == own)
            .map(|b| {
                let mut b = b.into_owned();
                b.id = EntityId(0);
                b
            })
            .collect()
    };
    let (crowd, alone, before) = (realms(3, &TECHS), realms(1, &TECHS), realms(3, &[]));
    assert_eq!(buildings(&crowd, true), buildings(&alone, true));
    assert_ne!(buildings(&crowd, true), buildings(&before, true));
    assert_eq!(buildings(&crowd, false), buildings(&before, false));
    // The walk itself: the player's own part of the walk over all buildings,
    // in the same order, though a tower has changed its kind.
    for player in (0..4).map(PlayerId) {
        let walked: Vec<_> = crowd
            .buildings()
            .filter(|b| b.player == player)
            .map(|b| b.id)
            .collect();
        assert_eq!(crowd.player_building_ids(player), walked, "{player:?}");
    }
}

#[test]
fn herbal_medicine_heals_garrisoned_units_six_times_faster() {
    let (mut w, _) = castle_player();
    let ticks = |w: &GameWorld| w.garrison_heal_ticks(PlayerId(0), BuildingKind::Barracks);
    let base = ticks(&w);
    learn(&mut w, Tech::HerbalMedicine);
    assert_eq!(ticks(&w), base / 6);
}
