use super::*;

impl Offices {
    pub(crate) fn snapshot(&self) -> Vec<Office> {
        self.records.values().cloned().collect()
    }

    pub(crate) fn restore(records: Vec<Office>) -> Option<Self> {
        let mut state = Self::default();
        for office in records {
            let id = office.id;
            if office.period == 0
                || office.phase >= office.period
                || office
                    .direct
                    .into_iter()
                    .chain(office.delegated)
                    .flatten()
                    .chain(office.standing_request)
                    .any(|intent| !id.rank.accepts(intent.goal))
            {
                return None;
            }
            if let Some(holder) = office.holder {
                if state.holders.insert((id.rank, holder), id).is_some() {
                    return None;
                }
                phase_set(&mut state.phases, &office).insert(id);
            } else {
                state.vacant.insert(&office);
            }
            if let Some(at) = office.wake {
                state
                    .wakes
                    .entry(id.rank)
                    .or_default()
                    .entry(at)
                    .or_default()
                    .insert(id);
            }
            if state.records.insert(id, office).is_some() {
                return None;
            }
        }
        for office in state.records.values() {
            if let Some(parent) = office.parent {
                if !parent.rank.commands(office.id.rank)
                    || !state
                        .records
                        .get(&parent)
                        .is_some_and(|p| p.player == office.player)
                {
                    return None;
                }
                state.children.entry(parent).or_default().insert(office.id);
            }
        }
        Some(state)
    }
}

impl Office {
    pub(crate) fn retime(&mut self, at: impl Fn(u64) -> u64) {
        self.period = at(self.period).max(1);
        self.phase = at(self.phase).min(self.period - 1);
        self.wake = self.wake.map(&at);
        for intent in self
            .direct
            .iter_mut()
            .chain(&mut self.delegated)
            .flatten()
            .chain(&mut self.standing_request)
        {
            intent.deadline = intent.deadline.map(&at);
        }
        if let Some(report) = &mut self.last_report {
            report.tick = at(report.tick);
            if let Some(threat) = &mut report.threat {
                threat.seen = at(threat.seen);
            }
            if let Some(reports::Notice::Intelligence { report, .. }) = &mut report.notice {
                for sighting in &mut report.contacts {
                    sighting.seen = at(sighting.seen);
                }
                for discovery in &mut report.discoveries {
                    discovery.seen = at(discovery.seen);
                }
            }
        }
    }
}

impl Offices {
    pub(crate) fn hash(&self, hash: &mut blake3::Hasher) {
        if !self.records.is_empty()
            && let Ok(bytes) = postcard::to_allocvec(&self.records)
        {
            hash.update(b"offices\0");
            // Records and mailboxes have a fixed, integer-only, versioned encoding.
            hash.update(&bytes);
        }
    }
}
