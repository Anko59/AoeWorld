//! One chronological record per pair. The two indexes are derived at load.
use super::*;

#[derive(Debug, Default)]
pub(crate) struct Meetings {
    pub(crate) order: Vec<(PlayerId, PlayerId)>,
    pairs: BTreeSet<(PlayerId, PlayerId)>,
    by_player: BTreeMap<PlayerId, Vec<PlayerId>>,
}

impl Meetings {
    pub(crate) fn record(&mut self, a: PlayerId, b: PlayerId) -> bool {
        let pair = seat_pair(a, b);
        if a == b || !self.pairs.insert(pair) {
            return false;
        }
        self.order.push(pair);
        self.by_player.entry(a).or_default().push(b);
        self.by_player.entry(b).or_default().push(a);
        true
    }

    pub(super) fn hash(&self, hash: &mut blake3::Hasher) {
        if self.order.is_empty() {
            return;
        }
        hash.update(b"realm meetings\0");
        hash.update(&(self.order.len() as u64).to_le_bytes());
        for (a, b) in &self.order {
            hash.update(&a.0.to_le_bytes());
            hash.update(&b.0.to_le_bytes());
        }
    }
}

impl GameWorld {
    /// Scenario relationships and first-hand sightings use the same record.
    pub fn introduce(&mut self, a: PlayerId, b: PlayerId) {
        self.diplomacy.meetings.record(a, b);
    }

    pub fn has_met(&self, a: PlayerId, b: PlayerId) -> bool {
        a == b || self.fog_disabled() || self.diplomacy.meetings.pairs.contains(&seat_pair(a, b))
    }

    /// Detect new contacts without copying a viewer's list during fan-out.
    pub fn met_count(&self, viewer: PlayerId) -> usize {
        if self.fog_disabled() {
            let players = &self.economy.players;
            return players.len() - usize::from(players.contains_key(&viewer));
        }
        self.diplomacy
            .meetings
            .by_player
            .get(&viewer)
            .map_or(0, Vec::len)
    }

    /// Oldest first. Fogless games need no quadratic table.
    pub fn met_realms(&self, viewer: PlayerId) -> Vec<PlayerId> {
        if self.fog_disabled() {
            return self
                .economy
                .players
                .keys()
                .copied()
                .filter(|&p| p != viewer)
                .collect();
        }
        self.diplomacy
            .meetings
            .by_player
            .get(&viewer)
            .cloned()
            .unwrap_or_default()
    }

    /// Append-only pairs for a league recorder following this game.
    pub fn meeting_pairs(&self) -> &[(PlayerId, PlayerId)] {
        &self.diplomacy.meetings.order
    }

    pub fn realm_meetings(&self) -> u64 {
        self.diplomacy.meetings.order.len() as u64
    }

    pub(super) fn require_meeting(&self, a: PlayerId, b: PlayerId) -> Result<(), EconomyError> {
        if self.has_met(a, b) {
            Ok(())
        } else {
            Err(EconomyError::UnmetRealm)
        }
    }
}
