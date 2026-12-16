//! The Governor (#1971): ownership of a province, Steward domains crossing its border (a
//! Steward belongs to the province it lives in, but its domain is its own radius), the
//! staffing and founding it pays for, vacancy, the King's orders and determinism.
use super::manager::pass;
use super::*;
use crate::{
    GOVERNOR_STEWARDS, Goal, GovernorGoal, GovernorOrder, OfficeId, OfficeRank, ProvinceRule,
};
use aoe_map::{CHUNK_TILES, ChunkRun, Province, ProvinceAtlas};

const P0: PlayerId = PlayerId(0);

fn second_town_center(w: &mut GameWorld) -> EntityId {
    w.insert_building(
        P0,
        BuildingKind::TownCenter,
        TileRect::from_xywh(150, 90, 4, 4),
        true,
    )
    .unwrap()
}

/// Chunk columns 0 to 3 are the first province, 4 to 7 the second.
fn atlas(ids: [u64; 2]) -> ProvinceAtlas {
    let columns = 256 / CHUNK_TILES;
    let provinces = ids
        .into_iter()
        .enumerate()
        .map(|(n, id)| {
            let runs: Vec<_> = (0..columns)
                .flat_map(|y| (0..columns).map(move |x| (x, y)))
                .filter(|&(x, _)| (x < 4) == (n == 0))
                .map(|(x, y)| ChunkRun {
                    chunk: (y * columns + x) as u32,
                    start: 0,
                    len: (CHUNK_TILES * CHUNK_TILES) as u16,
                })
                .collect();
            let seat = TileCoord::new(if n == 0 { 60 } else { 190 }, 60);
            Province {
                id,
                area: runs.iter().map(|run| u32::from(run.len)).sum(),
                centre: seat,
                seat,
                harbour: None,
                terrain: Default::default(),
                resources: [5_000; 4],
                runs,
                neighbors: Vec::new(),
            }
        })
        .collect();
    ProvinceAtlas {
        side: 256,
        provinces,
    }
}

fn world_with_provinces(ids: [u64; 2]) -> (GameWorld, EntityId) {
    let (mut w, town_center) = setup();
    w.install_provinces(atlas(ids));
    (w, town_center)
}

fn tick_hz(w: &GameWorld) -> u32 {
    w.config().tick_hz
}

fn sitting(w: &GameWorld, building: EntityId, kind: UnitKind) -> Option<EntityId> {
    w.building(building)?
        .garrison
        .iter()
        .find(|g| g.unit.kind == kind)
        .map(|g| g.unit.id)
}

/// Train a Governor at `building` and let it sit down.
fn governor_at(w: &mut GameWorld, building: EntityId) -> EntityId {
    w.issue_train(P0, building, UnitKind::Governor).unwrap();
    for _ in 0..(70 * tick_hz(w)) {
        w.advance();
        if let Some(id) = sitting(w, building, UnitKind::Governor) {
            return id;
        }
    }
    panic!("the Governor never sat down");
}

fn seated_steward(w: &mut GameWorld, town_center: EntityId) -> EntityId {
    let id = trained(w, town_center);
    w.issue_garrison(P0, id, town_center).unwrap();
    advance(w, 2);
    id
}

fn castle_in_second_province(w: &mut GameWorld) -> EntityId {
    let rules = BuildingKind::Castle.rules();
    w.insert_building(
        P0,
        BuildingKind::Castle,
        TileRect::from_xywh(160, 150, rules.side, rules.depth),
        true,
    )
    .unwrap()
}

#[test]
fn a_governor_costs_what_the_spec_says_and_owns_its_province_while_it_sits() {
    let (mut w, town_center) = world_with_provinces([1, 2]);
    let before = w.player_economy(P0).unwrap().stockpile;
    w.issue_train(P0, town_center, UnitKind::Governor).unwrap();
    let after = w.player_economy(P0).unwrap().stockpile;
    assert_eq!(
        (
            before.food - after.food,
            before.gold - after.gold,
            before.stone - after.stone,
            before.wood - after.wood
        ),
        (1_500, 1_500, 300, 0)
    );
    assert_eq!(
        w.issue_train(P0, town_center, UnitKind::Governor),
        Err(EconomyError::GovernorExists),
        "one in training already"
    );
    assert_eq!(w.province_rule(1), ProvinceRule::Ungoverned);
    w.cancel_production_head_for_test(P0, town_center).unwrap();
    let governor = governor_at(&mut w, town_center);
    assert_eq!(w.province_rule(1), ProvinceRule::Governed(P0));
    assert_eq!(w.province_rule(2), ProvinceRule::Ungoverned);
    assert_eq!(w.province_governor(P0, 1), Some(governor));
    assert_eq!(
        w.issue_train(P0, town_center, UnitKind::Governor),
        Err(EconomyError::GovernorExists),
        "one sits already"
    );
    w.issue_ungarrison(P0, town_center, Some(governor)).unwrap();
    assert_eq!(w.province_rule(1), ProvinceRule::Ungoverned);
}

#[test]
fn a_governor_is_trained_only_inside_a_province() {
    let (mut w, town_center) = setup();
    assert_eq!(
        w.issue_train(P0, town_center, UnitKind::Governor),
        Err(EconomyError::WrongUnitKind),
        "no atlas, no province"
    );
}

#[test]
fn a_stewards_domain_crosses_the_province_border() {
    // One Town Center west of the border: land east of it is in its walking
    // reach and no other domain is nearer, atlas or not.
    let probe = |atlas: bool| {
        let (mut w, first) = setup();
        if atlas {
            w.install_provinces(self::atlas([1, 2]));
        }
        let a = seated_steward(&mut w, first);
        pass(&mut w);
        let home = &w.economy.steward_homes[&a];
        let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 92)).unwrap();
        (home.owns(at(120)), home.owns(at(135)), home.owns(at(180)))
    };
    assert_eq!(probe(false), (true, true, true));
    // The border at tile 128 does not clip the domain: the Steward belongs
    // to province 1, but its domain is its own radius only.
    assert_eq!(probe(true), (true, true, true));
}

#[test]
fn a_finished_builder_takes_the_adjacent_foundation_across_the_province_border() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let steward = seated_steward(&mut w, first);
    let at = |x: i32| TileCoord::new(x, 92);
    let builder = w
        .spawn_villager(P0, WorldPosition::from_tile_center(at(124)).unwrap())
        .unwrap();
    // Busy on a foundation west of the border, the builder is adopted by
    // the Steward whose Town Center stands in province 1.
    let house = w
        .issue_build(P0, &[builder], BuildingKind::House, at(120), false)
        .unwrap();
    for _ in 0..600 {
        if w.steward_controller(builder) == Some(steward) {
            break;
        }
        w.advance();
    }
    assert_eq!(w.steward_controller(builder), Some(steward));
    assert_eq!(w.economy.builders[&builder].building, house);
    // The next foundation starts just east of the border at tile 128.
    let site = w
        .insert_building(
            P0,
            BuildingKind::House,
            TileRect::from_xywh(129, 92, 2, 2),
            false,
        )
        .unwrap();
    for _ in 0..2_000 {
        w.advance();
        if w.building(house).is_some_and(|b| b.is_complete()) {
            break;
        }
    }
    assert!(w.building(house).is_some_and(|b| b.is_complete()));
    assert_eq!(
        w.economy.builders.get(&builder).map(|t| t.building),
        Some(site),
        "the finished builder must take the foundation next to it, province or not"
    );
}

#[test]
fn a_finished_builder_takes_the_near_foundation_not_the_far_one_across_the_border() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let steward = seated_steward(&mut w, first);
    let at = |x: i32| TileCoord::new(x, 92);
    let builder = w
        .spawn_villager(P0, WorldPosition::from_tile_center(at(124)).unwrap())
        .unwrap();
    // Busy on a foundation west of the border, the builder is adopted by
    // the Steward whose Town Center stands in province 1.
    let house = w
        .issue_build(P0, &[builder], BuildingKind::House, at(120), false)
        .unwrap();
    for _ in 0..600 {
        if w.steward_controller(builder) == Some(steward) {
            break;
        }
        w.advance();
    }
    assert_eq!(w.steward_controller(builder), Some(steward));
    assert_eq!(w.economy.builders[&builder].building, house);
    // A far foundation of the same owner, placed first (lower id), well
    // west of the house: finishing must not send the builder there.
    let far = w
        .insert_building(
            P0,
            BuildingKind::House,
            TileRect::from_xywh(40, 92, 2, 2),
            false,
        )
        .unwrap();
    assert!(!w.building(far).unwrap().is_complete());
    // The next foundation, placed for the builder's Steward just east of
    // the border: a few tiles from the house the builder is finishing.
    let site = w
        .insert_building(
            P0,
            BuildingKind::House,
            TileRect::from_xywh(129, 92, 2, 2),
            false,
        )
        .unwrap();
    for _ in 0..2_000 {
        w.advance();
        if w.building(house).is_some_and(|b| b.is_complete()) {
            break;
        }
    }
    assert!(w.building(house).is_some_and(|b| b.is_complete()));
    assert_eq!(
        w.economy.builders.get(&builder).map(|t| t.building),
        Some(site),
        "the finished builder must take the foundation next to it, \
         not walk to the far one"
    );
}

#[test]
fn a_governor_trains_and_seats_the_stewards_of_its_province_only() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let second = second_town_center(&mut w);
    let before = w.player_economy(P0).unwrap().stockpile;
    let governor = governor_at(&mut w, first);
    assert!(w.office_held_by(OfficeRank::Governor, governor).is_some());
    let queued = |w: &GameWorld| {
        w.building(first)
            .unwrap()
            .queued_units()
            .any(|kind| kind == UnitKind::Steward)
    };
    while !queued(&w) {
        w.advance();
        assert!(w.tick().0 < 1_500, "no Steward was queued");
    }
    let paid = w.player_economy(P0).unwrap().stockpile;
    assert!(
        before.food - paid.food >= 2_400,
        "the realm paid for the Governor and the Steward"
    );
    let ticks = 60 * tick_hz(&w) + 120;
    advance(&mut w, ticks);
    assert!(
        sitting(&w, first, UnitKind::Steward).is_some(),
        "its Town Center has a Steward"
    );
    assert!(
        sitting(&w, second, UnitKind::Steward).is_none(),
        "the other province is nobody's"
    );
    let card = w.governor_card(governor).unwrap();
    assert_eq!(
        (card.stewards, card.province),
        (2, 1),
        "both Town Centers of province 1"
    );
    assert!(usize::from(card.stewards) <= GOVERNOR_STEWARDS);
}

#[test]
fn a_governor_in_a_castle_founds_a_town_where_the_province_has_none() {
    let (mut w, _) = world_with_provinces([1, 2]);
    let castle = castle_in_second_province(&mut w);
    governor_at(&mut w, castle);
    assert_eq!(w.province_rule(2), ProvinceRule::Governed(P0));
    let ticks = 60 * tick_hz(&w);
    advance(&mut w, ticks);
    let founded: Vec<_> = w
        .player_buildings_of(P0, BuildingKind::TownCenter)
        .filter(|b| b.footprint.min.x >= 128)
        .map(|b| b.footprint.min)
        .collect();
    assert_eq!(founded.len(), 1, "one town founded in the second province");
    assert!((founded[0].x - 190).abs() <= 24 && (founded[0].y - 60).abs() <= 24);
}

#[test]
fn the_office_goes_vacant_when_the_governor_leaves_and_stewards_keep_working() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let steward = seated_steward(&mut w, first);
    let governor = governor_at(&mut w, first);
    w.issue_governor_order(P0, governor, GovernorOrder::Focus([0, 100, 0, 0]))
        .unwrap();
    w.issue_ungarrison(P0, first, Some(governor)).unwrap();
    advance(&mut w, 2);
    let office = w.office(OfficeId::governor(P0, 1)).unwrap();
    assert_eq!(office.holder, None);
    assert!(
        office.direct_intent(w.tick().0).is_some(),
        "the branch keeps its last orders"
    );
    assert_eq!(w.province_rule(1), ProvinceRule::Ungoverned);
    assert_eq!(w.steward_town_center(steward), Some(first));
    w.issue_delete(P0, &[governor]).unwrap();
    advance(&mut w, 2);
    assert_eq!(w.province_governor(P0, 1), None);
    assert_eq!(w.steward_town_center(steward), Some(first));
    // The player trains a new one, which takes the vacant office with its orders.
    let next = governor_at(&mut w, first);
    assert_eq!(w.province_governor(P0, 1), Some(next));
    assert!(w.governor_card(next).unwrap().held_by_king);
}

#[test]
fn the_kings_orders_replace_the_intent_and_are_held_until_released() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let steward = seated_steward(&mut w, first);
    let governor = governor_at(&mut w, first);
    assert!(!w.governor_card(governor).unwrap().held_by_king);
    w.issue_governor_order(P0, governor, GovernorOrder::Focus([0, 100, 0, 0]))
        .unwrap();
    let card = w.governor_card(governor).unwrap();
    assert!(card.held_by_king);
    assert_eq!(
        card.intent.unwrap().goal,
        Goal::Governor(GovernorGoal::Focus([0, 100, 0, 0]))
    );
    assert_eq!(w.steward_settings(steward).unwrap().weights, [0, 100, 0, 0]);
    let near = TileCoord::new(100, 120);
    w.issue_governor_order(P0, governor, GovernorOrder::FoundTown(near))
        .unwrap();
    let card = w.governor_card(governor).unwrap();
    assert_eq!(
        card.intent.unwrap().goal,
        Goal::Governor(GovernorGoal::FoundTown),
        "a new order replaces the last"
    );
    assert_eq!(
        w.issue_governor_order(PlayerId(1), governor, GovernorOrder::Release),
        Err(EconomyError::NotOwner)
    );
    assert_eq!(
        w.issue_governor_order(P0, governor, GovernorOrder::Focus([0; 4])),
        Err(EconomyError::InvalidStewardSettings)
    );
    let ticks = 60 * tick_hz(&w);
    advance(&mut w, ticks);
    let card = w.governor_card(governor).unwrap();
    assert!(!card.held_by_king, "founding the town fulfils the order");
    assert!(
        w.player_buildings_of(P0, BuildingKind::TownCenter)
            .any(|b| (b.footprint.min.x - near.x).abs() <= 24
                && (b.footprint.min.y - near.y).abs() <= 24
                && b.id != first)
    );
    w.issue_governor_order(P0, governor, GovernorOrder::Focus([100, 0, 0, 0]))
        .unwrap();
    w.issue_governor_order(P0, governor, GovernorOrder::Release)
        .unwrap();
    assert!(!w.governor_card(governor).unwrap().held_by_king);
}

#[test]
fn decisions_replay_identically_on_one_and_four_workers() {
    fn run(threads: usize) -> Vec<[u8; 32]> {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                // Provinces 1 and 51 share a phase, so both Governors decide on one tick.
                let (mut w, first) = world_with_provinces([1, 51]);
                let castle = castle_in_second_province(&mut w);
                governor_at(&mut w, first);
                governor_at(&mut w, castle);
                (0..400)
                    .map(|_| {
                        w.advance();
                        w.canonical_hash()
                    })
                    .collect()
            })
    }
    assert_eq!(run(1), run(4));
}

fn neighbour_town_center(w: &mut GameWorld) -> EntityId {
    w.insert_building(
        P0,
        BuildingKind::TownCenter,
        TileRect::from_xywh(30, 100, 4, 4),
        true,
    )
    .unwrap()
}

#[test]
fn one_governor_per_province_is_held_across_every_building_of_it() {
    let (mut w, town_center) = world_with_provinces([1, 2]);
    let neighbour = neighbour_town_center(&mut w);
    let other_province = second_town_center(&mut w);
    w.issue_train(P0, town_center, UnitKind::Governor).unwrap();
    assert_eq!(
        w.issue_train(P0, neighbour, UnitKind::Governor),
        Err(EconomyError::GovernorExists),
        "queued at another building of the same province"
    );
    w.issue_train(P0, other_province, UnitKind::Governor)
        .expect("another province has its own Governor");
    w.cancel_production_head_for_test(P0, town_center).unwrap();
    let governor = governor_at(&mut w, town_center);
    assert_eq!(
        w.issue_train(P0, neighbour, UnitKind::Governor),
        Err(EconomyError::GovernorExists),
        "seated at another building of the same province"
    );
    // Out on foot and ordered to the neighbour, the Governor still holds the claim.
    w.issue_ungarrison(P0, town_center, Some(governor)).unwrap();
    w.issue_garrison(P0, governor, neighbour).unwrap();
    assert_eq!(
        w.issue_train(P0, town_center, UnitKind::Governor),
        Err(EconomyError::GovernorExists),
        "en route to a building of the province"
    );
}

#[test]
fn a_second_governor_arriving_never_displaces_the_seated_one() {
    let (mut w, town_center) = world_with_provinces([1, 2]);
    let neighbour = neighbour_town_center(&mut w);
    for i in 0..40 {
        let rect = TileRect::from_xywh(3 + i * 3, 180, 2, 2);
        w.insert_building(P0, BuildingKind::House, rect, true)
            .unwrap();
    }
    let first = governor_at(&mut w, town_center);
    w.issue_ungarrison(P0, town_center, Some(first)).unwrap();
    w.issue_train(P0, town_center, UnitKind::Governor).unwrap();
    let ticks = 150 * tick_hz(&w);
    advance(&mut w, ticks);
    let second = sitting(&w, town_center, UnitKind::Governor).expect("the second sat down");
    assert_eq!(
        w.issue_garrison(P0, first, neighbour),
        Err(EconomyError::GovernorExists),
        "ordering it in is refused"
    );
    // An order that slipped through (placed before the seat was taken) is refused on arrival.
    w.economy.garrison_orders.insert(first, neighbour);
    let ticks = 30 * tick_hz(&w);
    advance(&mut w, ticks);
    assert_eq!(w.province_governor(P0, 1), Some(second));
    assert!(w.unit(first).is_some(), "the latecomer stays outside");
    assert!(!w.economy.garrison_orders.contains_key(&first));
    assert_eq!(w.province_rule(1), ProvinceRule::Governed(P0));
}
