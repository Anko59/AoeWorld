//! The minute's record for the server's owner: losses, fights, land and work.
use super::super::fights::{Fallen, Fights};
use super::*;

use aoe_core::TileCoord;

const MINUTE: u64 = 60 * aoe_core::REFERENCE_HZ as u64;

fn fallen(x: i32, y: i32, owner: u16, killer: u16) -> Fallen {
    Fallen {
        at: TileCoord::new(x, y),
        owner: PlayerId(owner),
        killer: Some(PlayerId(killer)),
        value: 60,
    }
}

#[test]
fn deaths_close_in_place_and_time_are_one_fight() {
    let mut fights = Fights::default();
    fights.fell(100, &fallen(100, 100, 0, 1));
    // The next square, and half a minute later.
    fights.fell(100 + MINUTE / 2, &fallen(150, 100, 1, 0));
    // Elsewhere at the same time.
    fights.fell(100 + MINUTE / 2, &fallen(900, 900, 2, 3));
    let told = fights.told(0, MINUTE);
    assert_eq!(told.len(), 2);
    assert_eq!((told[0].dead, told[0].from), (2, 100));
    assert_eq!(told[0].places, [250, 200]);
    let side = told[0].sides[&PlayerId(0)];
    assert_eq!((side.lost, side.killed), (1, 1));
    assert_eq!((side.value_lost, side.value_killed), (60, 60));

    // It goes on over the minute and keeps its number and its dead.
    fights.fell(100 + MINUTE, &fallen(120, 100, 0, 1));
    let on = fights.told(MINUTE, 2 * MINUTE);
    assert_eq!(on.len(), 1, "a fight without a new death is not told again");
    assert_eq!((on[0].number, on[0].dead), (told[0].number, 3));

    // The same place after a longer pause is another fight.
    fights.fell(5 * MINUTE, &fallen(100, 100, 0, 1));
    let next = fights.told(2 * MINUTE, 5 * MINUTE);
    assert_eq!((next.len(), next[0].dead), (1, 1));
    assert_ne!(next[0].number, told[0].number);
}
