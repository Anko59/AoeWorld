//! An army marches in a line only at the narrow place (#2317: "units moving as
//! lines too often"): not far before it, and not once it is behind.
use super::*;
use crate::BuildingKind;

/// Where the narrow place ends; the goal lies far behind it.
const EXIT: i32 = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    /// A street four tiles wide between two rows of houses.
    Town,
    /// A forest that reaches into one half of the army's way.
    ForestEdge,
}

#[derive(Debug, Default)]
struct Spell {
    /// Ticks in fewer files than the army has at full width.
    narrow: u32,
    /// The same with nine in ten soldiers past the exit.
    most_past: u32,
    /// Tiles between the first soldier and the entrance when files began.
    early: i32,
}

fn march(place: Place, count: i32) -> Spell {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let side = f64::from(count).sqrt().ceil() as i32;
    let ids: Vec<_> = (0..count)
        .map(|n| {
            let at = center(20 + n % side, 50 - side / 2 + n / side);
            w.spawn_kind(PlayerId(0), UnitKind::Militia, at).unwrap()
        })
        .collect();
    let entrance = EXIT - 24;
    match place {
        Place::Town => {
            for x in (entrance..EXIT).step_by(2) {
                for row in 0..12 {
                    for y in [46 - 2 * row, 52 + 2 * row] {
                        let lot = TileRect::from_xywh(x, y, 2, 2);
                        w.insert_building(PlayerId(0), BuildingKind::House, lot, true)
                            .unwrap();
                    }
                }
            }
        }
        Place::ForestEdge => crate::game_world::tests::group_baseline::forest(
            &mut w,
            TileRect::from_xywh(entrance, 52, EXIT - entrance, 30),
        ),
    }
    // Fed for the march, or the soldiers desert on the way.
    w.provision(PlayerId(0), aoe_core::FOOD_SPOIL_FLOOR);
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(220, 50),
        false,
        false,
    )
    .unwrap();
    let mut spell = Spell::default();
    for tick in 1..=12_000 {
        w.advance();
        let (files, full) = w.formation_files(ids[0]).unwrap();
        if files >= full {
            if tick % 100 == 0
                && ids.iter().all(|&id| {
                    w.unit(id).unwrap().position == w.formation_destination_slot(id).unwrap()
                })
            {
                return spell;
            }
            continue;
        }
        let mut xs: Vec<_> = ids
            .iter()
            .map(|&id| w.unit(id).unwrap().position.tile_floor().x)
            .collect();
        xs.sort_unstable();
        if spell.narrow == 0 {
            spell.early = entrance - xs[xs.len() - 1];
        }
        spell.narrow += 1;
        spell.most_past += u32::from(xs[xs.len() / 10] >= EXIT);
    }
    panic!("{place:?}: not all soldiers reached their slots at full width: {spell:?}");
}

#[test]
fn an_army_is_in_a_line_only_at_the_narrow_place() {
    // The old lead distance grew with the block's width. Use the widest block.
    for place in [Place::Town, Place::ForestEdge] {
        let spell = march(place, 200);
        assert!(
            spell.narrow > 0 || place != Place::Town,
            "{place:?}: {spell:?}"
        );
        assert!(
            spell.most_past <= 100,
            "in a line long after {place:?}: {spell:?}"
        );
        assert!(
            spell.early <= 24,
            "in a line far ahead of {place:?}: {spell:?}"
        );
    }
}
