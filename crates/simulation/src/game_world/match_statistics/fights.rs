//! Every fight of the match with its place and what each side lost, for whoever
//! runs the server. A death joins the fight that last had one within a
//! neighbouring square; the work is one look-up of nine squares per death.
use aoe_core::{PlayerId, REFERENCE_HZ, TileCoord};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Side of the squares deaths are matched in, tiles.
const SQUARE: i32 = 48;
/// A fight without a death for this long is over, in reference ticks.
const PAUSE: u64 = 60 * REFERENCE_HZ as u64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct FightSide {
    pub lost: u32,
    pub value_lost: u64,
    pub killed: u32,
    pub value_killed: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Fight {
    /// The tick of its first death and its number in the match since the last load.
    pub from: u64,
    pub number: u32,
    pub until: u64,
    pub dead: u32,
    /// Sum of the tiles where its units fell; divided by `dead`, its middle.
    pub places: [i64; 2],
    pub sides: BTreeMap<PlayerId, FightSide>,
}

/// A unit that fell to a weapon.
pub(super) struct Fallen {
    pub at: TileCoord,
    pub owner: PlayerId,
    pub killer: Option<PlayerId>,
    pub value: u64,
}

#[derive(Debug, Default)]
pub(super) struct Fights {
    running: BTreeMap<u32, Fight>,
    /// The fight that last had a death in a square, and when.
    squares: BTreeMap<(i32, i32), (u64, u32)>,
    next: u32,
}

impl Fights {
    pub(super) fn fell(&mut self, now: u64, fallen: &Fallen) {
        let (x, y) = (
            fallen.at.x.div_euclid(SQUARE),
            fallen.at.y.div_euclid(SQUARE),
        );
        let near = (y - 1..=y + 1)
            .flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y)))
            .filter_map(|square| self.squares.get(&square))
            .filter(|(last, _)| now.saturating_sub(*last) <= PAUSE)
            .max()
            .map(|(_, number)| *number);
        let number = near.unwrap_or_else(|| {
            self.next += 1;
            self.next
        });
        self.squares.insert((x, y), (now, number));
        let fight = self.running.entry(number).or_insert_with(|| Fight {
            from: now,
            number,
            ..Fight::default()
        });
        fight.until = now;
        fight.dead += 1;
        fight.places[0] += i64::from(fallen.at.x);
        fight.places[1] += i64::from(fallen.at.y);
        let owner = fight.sides.entry(fallen.owner).or_default();
        owner.lost += 1;
        owner.value_lost += fallen.value;
        if let Some(killer) = fallen.killer {
            let killer = fight.sides.entry(killer).or_default();
            killer.killed += 1;
            killer.value_killed += fallen.value;
        }
    }

    /// Every fight that had a death since the last call, as it stands now; the
    /// ended ones are forgotten.
    pub(super) fn told(&mut self, since: u64, now: u64) -> Vec<Fight> {
        let over = |last: u64| now.saturating_sub(last) > PAUSE;
        let told = self
            .running
            .values()
            .filter(|fight| fight.until > since)
            .cloned()
            .collect();
        self.running.retain(|_, fight| !over(fight.until));
        self.squares.retain(|_, (last, _)| !over(*last));
        told
    }

    pub(super) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::tree;
        tree(&self.running)
            + tree(&self.squares)
            + self
                .running
                .values()
                .map(|fight| tree(&fight.sides))
                .sum::<usize>()
    }
}
