//! Credited deliveries by Steward district.
use super::economy::District;
use super::*;
use crate::game_world::economy::{Economy, Income};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct OfficeIncome {
    pub(super) districts: BTreeMap<OfficeId, Income>,
}

impl OfficeIncome {
    /// What a district's Steward office saw delivered in the last minute.
    pub(crate) fn districts_recent(&self, id: OfficeId, tick: u64, hz: u32) -> [u64; 4] {
        self.districts
            .get(&id)
            .map_or([0; 4], |income| income.recent(tick, hz))
    }

    pub(crate) fn hash(&self, hash: &mut blake3::Hasher) {
        if !self.districts.is_empty()
            && let Ok(bytes) = postcard::to_allocvec(self)
        {
            hash.update(b"office income\0");
            hash.update(&bytes);
        }
    }
}

impl Economy {
    pub(crate) fn record_office_delivery(
        &mut self,
        player: PlayerId,
        source: (TileCoord, Option<EntityId>),
        tick: u64,
        hz: u32,
        kind: usize,
        amount: u32,
    ) {
        let (source, local) = source;
        let works = local.and_then(|holder| self.offices.held_by(OfficeRank::Castellan, holder));
        let district = self
            .provinces
            .at(source)
            .map(District::Province)
            .or_else(|| {
                let works = self.offices.get(works?)?;
                Some(works.territory.into())
            });
        if let Some(district) = district {
            let id = OfficeId::steward(player, district);
            if self.offices.get(id).is_some() {
                self.office_income
                    .districts
                    .entry(id)
                    .or_default()
                    .record(tick, hz, kind, amount);
            }
        }
    }
}

impl OfficeIncome {
    pub(crate) fn storage_bytes(&self) -> usize {
        crate::game_world::changes::memory::tree(&self.districts)
    }
}
