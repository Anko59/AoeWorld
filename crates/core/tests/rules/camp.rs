//! War camps: what may stand where, and the orders that build one.
use aoe_core::{
    CAMP_REACH, Camp, CampGap, CampOrder, CampPiece, CampRefusal, CampShape, CampSite, TileCoord,
    camp_gaps, camp_orders,
};

const BARRACKS: u8 = 1;
const PALISADE: u8 = 2;
const STONE: u8 = 3;
const GATE: u8 = 4;
const DOCK: u8 = 9;

fn shape(kind: u8) -> Option<CampShape> {
    let (size, piece) = match kind {
        BARRACKS => ([3, 3], CampPiece::Building),
        PALISADE => ([1, 1], CampPiece::Wall(0)),
        STONE => ([1, 1], CampPiece::Wall(1)),
        GATE => ([4, 1], CampPiece::Gate(1)),
        _ => return None,
    };
    Some(CampShape { size, piece })
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn count(camp: &Camp, kind: u8) -> usize {
    camp.sites.iter().filter(|site| site.kind == kind).count()
}

#[test]
fn buildings_never_overlap_and_a_refused_move_changes_nothing() {
    let mut camp = Camp::new("Front");
    camp.add(BARRACKS, at(0, 0), shape).unwrap();
    assert_eq!(camp.add(BARRACKS, at(2, 2), shape), Err(CampRefusal::Taken));
    camp.add(BARRACKS, at(3, 0), shape).unwrap();
    assert_eq!(camp.add(DOCK, at(9, 9), shape), Err(CampRefusal::Kind));
    let far = at(CAMP_REACH - 1, 0);
    assert_eq!(camp.add(BARRACKS, far, shape), Err(CampRefusal::TooFar));

    let before = camp.clone();
    let refused = camp.shift(at(4, 1), at(-1, 0), shape);
    assert_eq!(refused, Err(CampRefusal::Taken));
    assert_eq!(camp, before);
    // A building may move over the ground it stands on itself.
    camp.shift(at(4, 1), at(1, 0), shape).unwrap();
    assert!(camp.valid(shape));
    assert_eq!(camp.take(at(6, 2), shape).unwrap().at, at(4, 0));
    assert_eq!(camp.take(at(6, 2), shape), None);
}

#[test]
fn a_wall_skips_what_stands_in_its_way_and_a_gate_takes_its_place_in_it() {
    let mut camp = Camp::new("Walled");
    camp.add(BARRACKS, at(-3, -1), shape).unwrap();
    assert_eq!(camp.add_line(STONE, [at(-6, 0), at(6, 0)], shape), Ok(10));
    assert_eq!(camp.add_line(STONE, [at(6, 1), at(6, 9)], shape), Ok(9));
    assert_eq!(
        camp.add_line(PALISADE, [at(6, 1), at(6, 9)], shape),
        Err(CampRefusal::Taken)
    );
    camp.add(GATE, at(6, 3), shape).unwrap();
    assert!(camp.sites.last().unwrap().turned, "it follows the wall");
    assert_eq!(count(&camp, STONE), 15);
    assert!(camp.valid(shape));
    // Turned across the wall it would stand on open ground: it may.
    camp.turn_gate(at(6, 5), shape).unwrap();
    assert!(!camp.sites.last().unwrap().turned);
    assert_eq!(camp.turn_gate(at(-3, 0), shape), Err(CampRefusal::Nothing));
}

#[test]
fn four_quarter_turns_bring_a_camp_back() {
    let mut camp = Camp::new("Turning");
    camp.add(BARRACKS, at(2, 1), shape).unwrap();
    camp.add_line(PALISADE, [at(-4, 6), at(8, 6)], shape)
        .unwrap();
    camp.add(GATE, at(0, 6), shape).unwrap();
    let mut turning = camp.clone();
    for quarter in 1..=4 {
        turning = turning.turned(shape);
        assert!(turning.valid(shape), "{turning:?}");
        let gate = turning.sites.iter().find(|site| site.kind == GATE);
        assert_eq!(gate.unwrap().turned, quarter % 2 == 1);
    }
    assert_eq!(turning, camp);
}

#[test]
fn a_walled_camp_is_a_few_orders_and_they_lay_every_piece_once() {
    let mut camp = Camp::new("Ring");
    for ends in [
        [at(0, 0), at(20, 0)],
        [at(20, 1), at(20, 20)],
        [at(0, 20), at(19, 20)],
        [at(0, 1), at(0, 19)],
    ] {
        camp.add_line(STONE, ends, shape).unwrap();
    }
    camp.add(GATE, at(8, 0), shape).unwrap();
    camp.add(BARRACKS, at(5, 5), shape).unwrap();
    let orders = camp_orders(&camp.sites, shape);
    assert!(orders.len() <= 8, "{orders:?}");
    let last = CampSite {
        kind: GATE,
        at: at(8, 0),
        turned: false,
    };
    assert_eq!(orders.last(), Some(&CampOrder::Building(last)));
    let mut laid = std::collections::BTreeSet::new();
    for order in orders {
        if let CampOrder::Line { from, to, .. } = order {
            for y in from.y..=to.y {
                for x in from.x..=to.x {
                    assert!(laid.insert((x, y)), "{x},{y} twice");
                }
            }
        }
    }
    let walls = camp.sites.iter().filter(|site| site.kind == STONE);
    assert_eq!(laid, walls.map(|site| (site.at.x, site.at.y)).collect());
}

#[test]
fn a_name_is_one_readable_line() {
    for name in ["", " ", "a\nb", " led", &"x".repeat(49)] {
        assert!(!Camp::new(name).valid(shape), "{name:?}");
    }
    assert!(Camp::new("Camp de l'Est").valid(shape));
}

/// The gaps round a barracks at 0, 0, as (from, to, tiles, passes).
fn gaps_round(kind: u8, others: &[(u8, i32, i32)]) -> Vec<CampGap> {
    let site = |kind, x, y| CampSite {
        kind,
        at: at(x, y),
        turned: false,
    };
    let sites: Vec<_> = others.iter().map(|&(k, x, y)| site(k, x, y)).collect();
    camp_gaps(&sites, site(kind, 0, 0), shape, |_, rect| Some(rect))
}

#[test]
fn free_tiles_are_told_to_the_nearest_neighbour_on_each_side() {
    // Two tiles before it along x, one behind it, and one more hidden further out.
    let gaps = gaps_round(
        BARRACKS,
        &[(BARRACKS, -5, 0), (BARRACKS, 4, 0), (BARRACKS, 9, 0)],
    );
    let told: Vec<_> = gaps.iter().map(|gap| (gap.tiles, gap.passes)).collect();
    assert_eq!(told, [(2, true), (1, true)]);
    assert_eq!((gaps[0].from, gaps[0].to), ([0, 3], [-4, 3]));
    assert_eq!((gaps[1].from, gaps[1].to), ([6, 3], [8, 3]));
    // One that only stands across the corner is beside no wall of it.
    assert!(gaps_round(BARRACKS, &[(BARRACKS, 4, 4)]).is_empty());
}

#[test]
fn two_neighbours_on_one_side_have_a_number_each_and_touching_ones_shut_the_way() {
    let gaps = gaps_round(BARRACKS, &[(BARRACKS, -2, 3), (BARRACKS, 1, 5)]);
    let told: Vec<_> = gaps.iter().map(|gap| (gap.tiles, gap.passes)).collect();
    assert_eq!(told, [(0, false), (2, true)]);
    assert_eq!(gaps[0].from, [1, 6]);
    assert_eq!(gaps[1].to, [4, 10]);
}

#[test]
fn walls_and_gates_close_up_but_a_house_against_a_wall_shuts_the_way() {
    let wall = [(STONE, -1, 0), (STONE, 4, 0)];
    assert!(gaps_round(GATE, &wall).is_empty());
    // What stands behind the wall is not measured through it.
    let long: Vec<_> = (4..10).map(|x| (STONE, x, 0)).collect();
    assert!(gaps_round(GATE, &[&long[..], &[(BARRACKS, 10, 0)]].concat()).is_empty());
    assert!(gaps_round(STONE, &[(STONE, 1, 0), (BARRACKS, 2, 0)]).is_empty());
    // A wall tells the ground to a building beside it.
    let gaps = gaps_round(STONE, &[(BARRACKS, 2, 0)]);
    assert_eq!((gaps.len(), gaps[0].tiles, gaps[0].passes), (1, 1, true));
    let gaps = gaps_round(BARRACKS, &wall);
    let told: Vec<_> = gaps.iter().map(|gap| (gap.tiles, gap.passes)).collect();
    assert_eq!(told, [(0, false), (1, true)]);
}

#[test]
fn ground_that_units_walk_over_never_shuts_the_way() {
    let farm = CampSite {
        kind: BARRACKS,
        at: at(3, 0),
        turned: false,
    };
    let own = CampSite {
        at: at(0, 0),
        ..farm
    };
    let gaps = camp_gaps(&[farm], own, shape, |_, _| None);
    assert_eq!((gaps[0].tiles, gaps[0].passes), (0, true));
}
