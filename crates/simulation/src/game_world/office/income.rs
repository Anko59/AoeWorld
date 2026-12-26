//! Credited deliveries belong to the Economy track. Works reads a local share
//! to protect its existing builders' reserve policy.
use super::economy::District;
use super::*;
use crate::game_world::IdMap;
use crate::game_world::economy::{Economy, Income};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct OfficeIncome {
    pub(crate) sites: IdMap<Income>,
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
        if (!self.sites.is_empty() || !self.districts.is_empty())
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
        if let Some(site) = local.filter(|_| works.is_some()) {
            self.office_income
                .sites
                .entry(site)
                .or_default()
                .record(tick, hz, kind, amount);
        }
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
        self.sites.storage_bytes() + crate::game_world::changes::memory::tree(&self.districts)
    }
}
