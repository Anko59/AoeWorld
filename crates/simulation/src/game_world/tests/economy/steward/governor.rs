//! The Governor (#1971): ownership of a province, Steward domains crossing its border (a
//! Steward belongs to the province it lives in, but its domain is its own radius), the
//! staffing and founding it pays for, vacancy, the King's orders and determinism.
use super::manager::pass;
use super::*;
use crate::{GovernorOrder, OfficeId, OfficeRank, ProvinceRule};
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
    atlas_split(ids, 4)
}

fn atlas_split(ids: [u64; 2], split: i32) -> ProvinceAtlas {
    let columns = 256 / CHUNK_TILES;
    let provinces = ids
        .into_iter()
        .enumerate()
        .map(|(n, id)| {
            let runs: Vec<_> = (0..columns)
                .flat_map(|y| (0..columns).map(move |x| (x, y)))
                .filter(|&(x, _)| (x < split) == (n == 0))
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

/// Two Stewards side by side: the realm ends between them, the walk does not.
#[test]
fn a_finished_builder_takes_the_foundation_in_the_next_stewards_realm() {
    let (mut w, first) = world_with_provinces([1, 2]);
    let steward = seated_steward(&mut w, first);
    let second = second_town_center(&mut w);
    seated_steward(&mut w, second);
    pass(&mut w);
    let at = |x: i32| WorldPosition::from_tile_center(TileCoord::new(x, 98)).unwrap();
    let edge = (100..150)
        .find(|&x| !w.economy.steward_homes[&steward].owns(at(x)))
        .unwrap();
    let builder = w.spawn_villager(P0, at(edge - 8)).unwrap();
    let place = |w: &mut GameWorld, x| {
        let rect = TileRect::from_xywh(x, 98, 2, 2);
        w.insert_building(P0, BuildingKind::House, rect, false)
            .unwrap()
    };
    let house = place(&mut w, edge - 6);
    w.issue_construct(P0, &[builder], house).unwrap();
    let site = place(&mut w, edge + 4);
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
        "the next foundation is beyond the realm of the builder's Steward"
    );
}

mod acts;
mod alerts;
mod conquest;
mod coverage;
mod deals;
mod settlement;
mod stops;
mod watch;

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
