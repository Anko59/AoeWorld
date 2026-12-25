//! Builders are chosen among those who can reach the site (#1063).
use super::super::*;
use aoe_core::TileRect;

const OWNER: PlayerId = PlayerId(0);

/// A village without villagers, a pen of walls holding five of them beside
/// (100, 100), and one free villager further off, near enough to be hired for the house
/// founded there.
fn penned() -> (GameWorld, Vec<EntityId>, EntityId, EntityId) {
    let (mut w, _, _) = village();
    let residents: Vec<_> = w
        .units()
        .filter(|u| u.kind == UnitKind::Villager)
        .map(|u| u.id)
        .collect();
    for id in residents {
        w.kill_unit(w.lookup[&id]);
        w.remove_unit(id);
    }
    fixture::survey(&mut w, OWNER, at(100, 100), 18);
    let mut walls = Vec::new();
    for y in 99..=101 {
        for x in 103..=109 {
            if y != 100 || x == 103 || x == 109 {
                let rect = TileRect::from_xywh(x, y, 1, 1);
                walls.push(
                    w.insert_building(OWNER, BuildingKind::PalisadeWall, rect, true)
                        .unwrap(),
                );
            }
        }
    }
    for x in 104..=108 {
        villager_at(&mut w, x, 100);
    }
    let free = villager_at(&mut w, 100, 110);
    let house = w
        .issue_build(OWNER, &[], BuildingKind::House, at(100, 100), false)
        .unwrap();
    (w, walls, free, house)
}

#[test]
fn a_villager_further_off_builds_what_the_nearest_cannot_reach() {
    let (mut w, _, free, house) = penned();
    for _ in 0..100 {
        w.advance();
        if w.economy.builders.contains_key(&free) {
            break;
        }
    }
    assert!(w.economy.builders.contains_key(&free));
    finish(&mut w, house, 3_000);
}

#[test]
fn a_site_with_no_way_waits_until_a_wall_goes() {
    let (mut w, walls, free, house) = penned();
    w.kill_unit(w.lookup[&free]);
    w.remove_unit(free);
    for _ in 0..200 {
        w.advance();
        assert!(w.economy.builders.values().all(|t| t.building != house));
    }
    assert!(w.construction_parked(house));
    // The west end of the pen.
    let west = walls
        .into_iter()
        .find(|&id| w.building(id).unwrap().footprint.min == at(103, 100))
        .unwrap();
    w.remove_building(west);
    finish(&mut w, house, 3_000);
    assert!(!w.construction_parked(house));
}
