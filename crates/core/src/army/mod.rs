//! Orders to raise an army, as the rules keep them and the page shows them.
//! A kind of unit is its wire code.
mod general;
use crate::WorldPosition;
pub use general::*;
use serde::{Deserialize, Deserializer, Serialize, de::Error};

/// Kinds in one order: a guard for frames. Neither the number of men nor the
/// number of open orders has a limit of its own.
pub const MAX_ARMY_KINDS: usize = 32;

/// What keeps an order from filling more queues.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum ArmyWait {
    #[default]
    Nothing,
    Food,
    Wood,
    Gold,
    Stone,
    Houses,
    /// No building can train what is left.
    Producer,
    /// No producer has a way to the gathering place.
    NoRoute,
}

/// The men of one kind in an order.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ArmyLine {
    pub kind: u16,
    pub wanted: u32,
    pub trained: u32,
    pub queued: u32,
}

impl ArmyLine {
    /// Men still to be put into a queue.
    pub fn left(self) -> u32 {
        self.wanted
            .saturating_sub(self.trained.saturating_add(self.queued))
    }
}

/// An open order as its player sees it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ArmyReport {
    pub id: u32,
    pub place: WorldPosition,
    #[serde(deserialize_with = "lines")]
    pub lines: Vec<ArmyLine>,
    pub waits: ArmyWait,
    /// Estimated seconds to the first and last arrivals still in queues.
    pub arrival_seconds: Option<[u64; 2]>,
    /// Captains who lead men of this order.
    pub captains: u8,
}

/// The open orders of one player, the oldest first.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ArmyReports(pub Vec<ArmyReport>);

/// The kinds of a new order and how many men of each.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ArmyMix(#[serde(deserialize_with = "mix")] pub Vec<(u16, u32)>);

impl ArmyMix {
    /// `total` men by the parts of each kind. The men left over by rounding go
    /// to the kinds that lost most by it, so the sum is `total`.
    pub fn split(total: u32, parts: &[(u16, u32)]) -> Self {
        let sum: u64 = parts.iter().map(|&(_, part)| u64::from(part)).sum();
        if sum == 0 {
            return Self::default();
        }
        let share = |part: u32| u64::from(total) * u64::from(part);
        let mut men: Vec<_> = parts.iter().map(|&(_, p)| share(p) / sum).collect();
        let mut order: Vec<_> = (0..parts.len()).collect();
        // Largest remainder first; equal ones stay in the order given.
        crate::sort_by_u64(&mut order, |&at| sum - share(parts[at].1) % sum);
        let missing = u64::from(total) - men.iter().sum::<u64>();
        for &at in order.iter().take(missing as usize) {
            men[at] += 1;
        }
        let counted = parts.iter().zip(men);
        Self(
            counted
                .filter(|(_, men)| *men > 0)
                .map(|(&(kind, _), men)| (kind, men as u32))
                .collect(),
        )
    }

    /// Whether every kind stands in it once, with at least one man.
    pub fn valid(&self) -> bool {
        let twice = |at: usize| self.0[..at].iter().any(|(kind, _)| *kind == self.0[at].0);
        (1..=MAX_ARMY_KINDS).contains(&self.0.len())
            && (0..self.0.len()).all(|at| self.0[at].1 > 0 && !twice(at))
    }
}

fn lines<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<ArmyLine>, D::Error> {
    let lines = Vec::<ArmyLine>::deserialize(d)?;
    if lines.len() > MAX_ARMY_KINDS {
        return Err(D::Error::custom("too many kinds in an army order"));
    }
    Ok(lines)
}

fn mix<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(u16, u32)>, D::Error> {
    let mix = ArmyMix(Vec::deserialize(d)?);
    if !mix.valid() {
        return Err(D::Error::custom("invalid army order"));
    }
    Ok(mix.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_army_is_split_by_its_parts_without_losing_a_man() {
        let parts = [(8, 3), (5, 2), (21, 1)];
        assert_eq!(
            ArmyMix::split(600, &parts).0,
            [(8, 300), (5, 200), (21, 100)]
        );
        for total in [1, 2, 7, 100, 1_001, u32::MAX] {
            let men = ArmyMix::split(total, &parts);
            let sum: u64 = men.0.iter().map(|(_, n)| u64::from(*n)).sum();
            assert_eq!(sum, u64::from(total));
            assert!(men.valid());
        }
        assert!(!ArmyMix::split(10, &[]).valid());
        assert!(!ArmyMix::split(0, &parts).valid());
        assert!(!ArmyMix(vec![(5, 1), (5, 2)]).valid());
    }
}
