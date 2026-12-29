//! The fights of the snapshots of one night: taken in turn from every snapshot, so that no hour
//! of the game supplies all of them.
use super::super::super::BoxError;
use super::super::moments::{Cast, Found, Game, Moment};
use super::super::scenarios::Size;
use super::super::scene::share;
use aoe_simulation::{UnitKind, army_class};
use std::collections::BTreeMap;

/// The smaller army of a big battle; the larger it is, the more it is wanted.
const BIG: Size = Size {
    about: 5_000,
    from: 40,
    to: 5_000,
};
/// The soldiers that attack a town at least.
const ATTACKERS: usize = 20;
/// Fights of one kind taken from one snapshot at most.
const OF_A_SNAPSHOT: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Fight {
    Battle,
    Assault,
}

impl Fight {
    pub fn name(self) -> &'static str {
        match self {
            Self::Battle => "battle",
            Self::Assault => "assault",
        }
    }
}

/// Two arms at least, each a tenth of the men.
pub(super) fn mixed(men: &[(aoe_core::EntityId, UnitKind)]) -> bool {
    let mut arms = BTreeMap::<usize, usize>::new();
    for class in men.iter().filter_map(|(_, kind)| army_class(*kind)) {
        *arms.entry(class).or_default() += 1;
    }
    arms.iter()
        .filter(|(class, n)| **class < 4 && share(**n, men.len()) >= 10.0)
        .count()
        >= 2
}

fn fits(found: &Found) -> bool {
    match &found.cast {
        Cast::Battle([a, b]) => mixed(a) && mixed(b),
        _ => true,
    }
}

/// The fights of both kinds in `game`, those most wanted first.
pub(super) fn of(game: &Game, seed: u64) -> Vec<(Fight, Moment)> {
    let battles = game.battles(&game.soldiers(), BIG);
    let assaults = game.assaults(ATTACKERS, 0);
    [(Fight::Battle, battles), (Fight::Assault, assaults)]
        .into_iter()
        .flat_map(|(fight, found)| {
            game.apart(&found, OF_A_SNAPSHOT, seed, fits)
                .into_iter()
                .map(|found| (fight, game.cut(found)))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Up to `count` fights of each kind, one of every snapshot in turn, both kinds in turn: a run
/// that is cut short has some of each.
pub(super) fn in_turn(
    snapshots: Vec<Vec<(Fight, Moment)>>,
    count: usize,
) -> Result<Vec<(Fight, Moment)>, BoxError> {
    let kinds = [Fight::Battle, Fight::Assault].map(|wanted| {
        let mut left: Vec<_> = snapshots
            .iter()
            .map(|found| found.iter().filter(|(fight, _)| *fight == wanted))
            .collect();
        let turns = (0..OF_A_SNAPSHOT).flat_map(|_| {
            left.iter_mut()
                .filter_map(Iterator::next)
                .collect::<Vec<_>>()
        });
        turns.take(count).cloned().collect::<Vec<_>>()
    });
    let [mut battles, mut assaults] = kinds.map(Vec::into_iter);
    let mut chosen = Vec::new();
    for _ in 0..count {
        chosen.extend(battles.next());
        chosen.extend(assaults.next());
    }
    if chosen.is_empty() {
        return Err("no big battle and no attack on a town in this night".into());
    }
    Ok(chosen)
}
