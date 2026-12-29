use super::*;
use crate::BuildingKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum WorksGoal {
    Build(BuildingKind),
    Fortify { toward: TileCoord },
    Road { from: TileCoord },
    Bridge { from: TileCoord },
    Repair,
}

impl OfficeId {
    pub(crate) fn warden(player: PlayerId, territory: Territory, root: Option<u64>) -> Self {
        Self {
            anchor: EntityId(0),
            rank: OfficeRank::WardenOfTheMarch,
            district: Some((
                player,
                root.map_or_else(|| territory.into(), economy::District::Province),
            )),
        }
    }

    pub(crate) const fn master_builder(site: EntityId) -> Self {
        Self::new(site, OfficeRank::MasterBuilder)
    }
}

impl Office {
    pub(crate) fn personal_works(&self, order: Option<Intent>) -> bool {
        order.is_some() && self.direct[1] == order
    }

    pub fn works_order(&self, tick: u64) -> Option<Intent> {
        [self.direct[1], self.standing_request, self.delegated[1]]
            .into_iter()
            .flatten()
            .find(|intent| matches!(intent.goal, Goal::WorksOrder(_)) && active(*intent, tick))
    }

    pub(crate) fn fortification_order(&self, tick: u64) -> Option<Intent> {
        [self.direct[1], self.delegated[1]]
            .into_iter()
            .flatten()
            .find(|intent| {
                matches!(intent.goal, Goal::WorksOrder(WorksGoal::Fortify { .. }))
                    && active(*intent, tick)
            })
    }
}

fn active(intent: Intent, tick: u64) -> bool {
    intent.deadline.is_none_or(|deadline| tick < deadline)
}

impl Offices {
    pub(crate) fn request_works(&mut self, id: OfficeId, request: Intent, now: u64) -> bool {
        let Some(office) = self.records.get_mut(&id) else {
            return false;
        };
        if office.standing_request == Some(request) {
            return true;
        }
        if office
            .standing_request
            .is_some_and(|prior| active(prior, now) && prior.priority >= request.priority)
        {
            return false;
        }
        office.standing_request = Some(request);
        true
    }

    pub(crate) fn set_delegated_works_order(
        &mut self,
        sender: OfficeId,
        id: OfficeId,
        order: Option<Intent>,
    ) {
        if let Some(intent) = order {
            self.send(sender, id, intent);
        } else if let Some(office) = self.records.get_mut(&id)
            && office.parent == Some(sender)
        {
            office.delegated[1] = None;
        }
    }

    pub(crate) fn finish_works_order(&mut self, id: OfficeId, finished: Intent) {
        if let Some(office) = self.records.get_mut(&id) {
            if office.direct[1] == Some(finished) {
                office.direct[1] = None;
                self.index_bill(id);
            } else if office.standing_request == Some(finished) {
                office.standing_request = None;
            }
        }
    }

    pub(crate) fn retire_master_builder(&mut self, site: EntityId) {
        let id = OfficeId::master_builder(site);
        self.vacate(id);
        if let Some(office) = self.records.remove(&id) {
            self.vacant.remove(&office);
            if let Some(parent) = office.parent
                && let Some(children) = self.children.get_mut(&parent)
            {
                children.remove(&id);
            }
        }
    }
}
