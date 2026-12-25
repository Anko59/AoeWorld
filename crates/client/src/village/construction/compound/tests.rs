use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

fn size(kind: BuildingKind) -> [i32; 2] {
    match kind {
        BuildingKind::House => [2, 2],
        BuildingKind::SiegeWorkshop => [4, 4],
        _ => [3, 3],
    }
}

#[wasm_bindgen_test]
fn every_group_is_a_block_around_the_click_with_streets_between_its_buildings() {
    let at = TileCoord::new(500, 500);
    for kinds in CHOICES {
        for count in [1, 5, 10, 20, 100] {
            let sites = layout(kinds, count, at, size);
            let houses = sites.iter().filter(|s| s.0 == BuildingKind::House).count();
            assert_eq!([sites.len(), houses], [2 * count, count], "{kinds:?}");
            let rect = |(kind, origin): (BuildingKind, TileCoord), grown: i32| {
                let [side, depth] = size(kind);
                TileRect::from_xywh(origin.x, origin.y, side + grown, depth + grown)
            };
            for (index, &a) in sites.iter().enumerate() {
                for &b in &sites[index + 1..] {
                    let house = a.0 == BuildingKind::House && b.0 == BuildingKind::House;
                    let gap = if house { HOUSE_GAP } else { 1 };
                    assert!(!meets(rect(a, gap), rect(b, gap)), "{a:?} touches {b:?}");
                }
                assert!((a.1.x - at.x).abs() < 40 && (a.1.y - at.y).abs() < 40);
            }
        }
    }
    assert!(layout(&[], 5, at, size).is_empty());
}

#[wasm_bindgen_test]
fn the_war_camp_holds_as_many_of_each_kind() {
    let sites = layout(CHOICES[0], 20, TileCoord::new(500, 500), size);
    for kind in CHOICES[0] {
        assert_eq!(sites.iter().filter(|site| site.0 == *kind).count(), 5);
    }
}

#[wasm_bindgen_test]
fn a_short_stock_lays_out_no_houses_without_their_buildings() {
    let wood = |wood| Stockpile {
        food: 0,
        wood,
        gold: 0,
        stone: 0,
    };
    let price = |kind: BuildingKind| wood(if kind == BuildingKind::House { 25 } else { 175 });
    for (stock, pairs) in [(100, 0), (300, 1), (400, 2), (2_000, 10)] {
        let sites = block(CHOICES[0], 10).into_iter();
        let sites = sites.filter_map(|site| Some((kind_of(site.kind)?, site)));
        let plan = pay(sites.collect(), wood(stock), price);
        let house = BuildingKind::House as u8;
        let houses = plan.sites.iter().filter(|site| site.kind == house);
        assert_eq!([plan.sites.len(), houses.count()], [2 * pairs, pairs]);
        assert_eq!(plan.cost, wood(200 * pairs as u32));
        assert_eq!(plan.unpaid, 20 - 2 * pairs);
    }
}

#[wasm_bindgen_test]
fn villagers_spread_over_the_sites_and_nobody_is_left_out() {
    for sites in [1, 7, 40] {
        for crew in [1, 3, 7, 40, 95] {
            let gangs: Vec<_> = (0..sites).map(|site| gang(crew, sites, site)).collect();
            let mut given = vec![0; crew];
            let mut firsts = vec![0; crew];
            for (gang, first) in &gangs {
                assert!(!gang.is_empty(), "every site has a builder");
                for member in gang.clone() {
                    given[member] += 1;
                    firsts[member] += usize::from(*first);
                }
            }
            assert!(
                firsts.iter().all(|&n| n == 1),
                "one order each replaces the old job"
            );
            let [least, most] = [given.iter().min().unwrap(), given.iter().max().unwrap()];
            assert!(
                most - least <= 1,
                "{crew} villagers on {sites} sites: {given:?}"
            );
        }
    }
    assert_eq!(gang(0, 5, 3), (0..0, true));
}
