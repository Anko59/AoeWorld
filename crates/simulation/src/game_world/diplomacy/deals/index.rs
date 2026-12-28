//! Runtime indexes. The ordered pair is stored once in a save. Only the two
//! parties see an offer. Idle ticks look at the first deadline, never all pairs.
use super::{BTreeSet, Pair, PlayerId};

#[derive(Debug, Default)]
pub(in crate::game_world::diplomacy) struct Deadlines {
    due: BTreeSet<(u64, Pair)>,
    by_player: BTreeSet<Pair>,
}

impl Deadlines {
    pub(in crate::game_world::diplomacy) fn start(&mut self, pair: Pair, end: u64) {
        self.due.insert((end, pair));
        self.by_player.insert(pair);
        self.by_player.insert((pair.1, pair.0));
    }

    pub(in crate::game_world::diplomacy) fn cancel(&mut self, pair: Pair, end: u64) {
        self.due.remove(&(end, pair));
        self.by_player.remove(&pair);
        self.by_player.remove(&(pair.1, pair.0));
    }

    pub(in crate::game_world::diplomacy) fn pop_due(&mut self, now: u64) -> Option<Pair> {
        let &(end, pair) = self.due.first()?;
        if end > now {
            return None;
        }
        self.cancel(pair, end);
        Some(pair)
    }

    pub(in crate::game_world::diplomacy) fn others(
        &self,
        player: PlayerId,
    ) -> impl Iterator<Item = PlayerId> + '_ {
        self.by_player
            .range((player, PlayerId(0))..=(player, PlayerId(u16::MAX)))
            .map(|&(_, other)| other)
    }
}
