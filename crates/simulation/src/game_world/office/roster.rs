use super::*;

impl OfficeId {
    pub(crate) const fn flotilla(harbor: EntityId, player: PlayerId, index: u32) -> Self {
        Self {
            anchor: harbor,
            rank: OfficeRank::Commodore,
            district: Some((player, economy::District::Flotilla(index))),
        }
    }
}

impl Offices {
    pub(crate) fn vacancy(
        &self,
        rank: OfficeRank,
        player: PlayerId,
        seat: TileCoord,
    ) -> Option<OfficeId> {
        self.vacant.0.get(&(rank, player, seat))?.first().copied()
    }

    pub(crate) fn spread(&self, rank: OfficeRank, period: u64, preferred: u64) -> u64 {
        let Some(phases) = self
            .phases
            .get(&rank)
            .and_then(|periods| periods.get(&period))
        else {
            return preferred % period;
        };
        (0..period)
            .map(|offset| (preferred + offset) % period)
            .min_by_key(|phase| phases.get(phase).map_or(0, BTreeSet::len))
            .unwrap_or(0)
    }

    pub(crate) fn held_by(&self, rank: OfficeRank, holder: EntityId) -> Option<OfficeId> {
        self.holders.get(&(rank, holder)).copied()
    }

    pub(crate) fn spread_vacant(&mut self, id: OfficeId) {
        let Some(office) = self
            .records
            .get(&id)
            .filter(|office| office.holder.is_none())
        else {
            return;
        };
        // A different office may have taken this phase during the vacancy.
        // Keep the seat's phase when it is still among the least loaded.
        let phase = self.spread(id.rank, office.period, office.phase);
        if let Some(office) = self.records.get_mut(&id) {
            office.phase = phase;
        }
    }

    pub(crate) fn appoint(&mut self, id: OfficeId, holder: EntityId) {
        if !self.records.contains_key(&id) {
            return;
        }
        if let Some(prior) = self.held_by(id.rank, holder)
            && prior != id
        {
            self.vacate(prior);
        }
        let Some(office) = self.records.get_mut(&id) else {
            return;
        };
        self.vacant.remove(office);
        if let Some(previous) = office.holder.replace(holder) {
            self.holders.remove(&(id.rank, previous));
        }
        self.holders.insert((id.rank, holder), id);
        phase_set(&mut self.phases, office).insert(id);
    }

    pub(crate) fn vacate(&mut self, id: OfficeId) {
        if let Some(office) = self.records.get_mut(&id)
            && let Some(holder) = office.holder.take()
        {
            self.holders.remove(&(id.rank, holder));
            phase_set(&mut self.phases, office).remove(&id);
            self.vacant.insert(office);
        }
    }
}

impl GameWorld {
    pub fn office_held_by(&self, rank: OfficeRank, holder: EntityId) -> Option<&Office> {
        self.office(self.economy.offices.held_by(rank, holder)?)
    }
}

#[derive(Debug, Default)]
pub(super) struct Vacancies(BTreeMap<(OfficeRank, PlayerId, TileCoord), BTreeSet<OfficeId>>);

impl Vacancies {
    fn key(office: &Office) -> (OfficeRank, PlayerId, TileCoord) {
        (office.id.rank, office.player, office.territory.seat)
    }

    pub(super) fn insert(&mut self, office: &Office) {
        self.0
            .entry(Self::key(office))
            .or_default()
            .insert(office.id);
    }

    pub(super) fn remove(&mut self, office: &Office) {
        let key = Self::key(office);
        if let Some(available) = self.0.get_mut(&key) {
            available.remove(&office.id);
            if available.is_empty() {
                self.0.remove(&key);
            }
        }
    }
}
