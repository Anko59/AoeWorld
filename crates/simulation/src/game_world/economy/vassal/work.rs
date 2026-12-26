//! Foundation progress reported by the castle, independent of who builds it.
use super::{plan::Site, *};

#[cfg(test)]
#[path = "../../tests/economy/vassal/planning/preview.rs"]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VassalJob {
    pub kind: BuildingKind,
    pub tile: TileCoord,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VassalJobs {
    pub count: u32,
    pub recent: [Option<VassalJob>; 3],
}

impl VassalJobs {
    fn preview(&mut self, job: VassalJob) {
        if let Some(slot) = self.recent.get_mut(self.count as usize) {
            *slot = Some(job);
        }
        self.count += 1;
    }

    fn finished(&mut self, job: VassalJob) {
        self.recent.rotate_right(1);
        self.recent[0] = Some(job);
        self.count = self.count.saturating_add(1);
    }
}

#[derive(Clone, Copy)]
pub(super) struct Deficit {
    pub(super) index: usize,
    pub(super) site: Site,
    /// The work pass already saw both standing and planned buildings.
    /// No site is laid or cancelled before the candidates are ranked.
    pub(super) occupied: bool,
}

#[derive(Default)]
pub(super) struct Workload {
    pub(super) deficits: Vec<Deficit>,
    pub(super) open: Vec<(EntityId, VassalJob)>,
    pub(super) repairs: Vec<(EntityId, VassalJob)>,
    complete: usize,
    total: usize,
    fortifications: [[u16; 2]; 3],
    road_tiles_left: u16,
}

impl Workload {
    /// Only the next job and the panel read this order. Construction
    /// ranks every deficit independently, breaking ties by plan index.
    pub(super) fn order_preview(&mut self) {
        let order = |d: &Deficit| (d.site.after_bridge(), d.site.tier, d.index);
        let visible = VassalJobs::default().recent.len();
        let all = self.deficits.as_mut_slice();
        let preview = if all.len() > visible {
            all.select_nth_unstable_by_key(visible, order).0
        } else {
            all
        };
        preview.sort_unstable_by_key(order);
    }
}

impl GameWorld {
    /// Works need the kind, footprint and completion state, which only
    /// change at building events. No queue or work progress is needed.
    /// A sleeping construction clock can add health, so check the clock
    /// if the stored value alone cannot establish that the site is live.
    pub(super) fn live_work_site(&self, id: EntityId) -> Option<&crate::GameBuilding> {
        let b = self.economy.buildings.get(&id)?;
        (b.hp > 0 || self.economy.construction.project(b).hp > 0).then_some(b)
    }

    pub(super) fn live_work_sites(
        &self,
        player: PlayerId,
        kind: BuildingKind,
    ) -> impl Iterator<Item = &crate::GameBuilding> {
        self.economy
            .dropoffs
            .get(&(player, kind))
            .into_iter()
            .flatten()
            .filter_map(|&id| self.live_work_site(id))
    }

    pub(super) fn vassal_workload(&self, d: &Domain, sites: &[Site]) -> Workload {
        let mut work = Workload {
            total: sites.len(),
            ..Workload::default()
        };
        let mut counted = BTreeSet::new();
        for (index, &site) in sites.iter().enumerate() {
            // A site laid over an own wall is the work; the wall under it is not.
            let standing = self.building_at(site.tile);
            let id = self
                .planned_at(d.player, site.tile)
                .filter(|_| {
                    standing
                        .and_then(|id| self.economy.buildings.get(&id))
                        .is_none_or(|b| b.player == d.player)
                })
                .or(standing);
            let building = id.and_then(|id| self.live_work_site(id)).filter(|b| {
                b.player == d.player
                    && (b.kind == site.kind || b.is_complete() && serves_site(b.kind, site.kind))
            });
            let complete = building.is_some_and(|b| b.is_complete());
            let fortification = match site.kind {
                kind if kind.is_tower() => Some(0),
                kind if kind.is_wall() => Some(1),
                kind if kind.is_gate() => Some(2),
                _ => None,
            };
            if let Some(index) = fortification {
                let [planned, built] = &mut work.fortifications[index];
                *planned = planned.saturating_add(1);
                *built = built.saturating_add(u16::from(complete));
            } else if site.kind == BuildingKind::Road && !complete {
                work.road_tiles_left = work.road_tiles_left.saturating_add(1);
            }
            match building {
                Some(b) if b.is_complete() => work.complete += 1,
                Some(b) if counted.insert(b.id) => work.open.push((b.id, job(b))),
                Some(_) => (),
                None => work.deficits.push(Deficit {
                    index,
                    site,
                    occupied: id.is_some(),
                }),
            }
        }
        for &id in &d.paid {
            if let Some(b) = self
                .live_work_site(id)
                .filter(|b| b.player == d.player && !b.is_complete())
                && counted.insert(id)
            {
                work.open.push((id, job(b)));
            }
        }
        work
    }

    pub(super) fn publish_vassal_work(&mut self, id: EntityId, work: Workload) {
        let mut current = VassalJobs::default();
        let mut planned = VassalJobs::default();
        let mut builders = 0;
        for (building, job) in work.repairs.into_iter().chain(work.open) {
            let assigned = self.economy.builders.assigned_count(building);
            builders += assigned;
            if assigned == 0 {
                planned.preview(job);
            } else {
                current.preview(job);
            }
        }
        for Deficit { site, .. } in work.deficits {
            planned.preview(VassalJob {
                kind: site.kind,
                tile: site.tile,
            });
        }
        let Some(domain) = self.economy.vassals.domains.get(&id) else {
            return;
        };
        let settings = domain.status.settings;
        let villagers = self
            .unit_census()
            .get(&domain.player)
            .map_or(0, |row| row[UnitKind::Villager as usize] as usize);
        let effects = VassalEffects {
            fortifications: work.fortifications,
            ring_radius: settings.ring_radius() as u16,
            road_tiles_left: work.road_tiles_left,
            surveying_roads: domain.pending.is_some(),
            builders: u16::try_from(builders).unwrap_or(u16::MAX),
            builder_limit: u16::try_from(settings.crew_limits(villagers).0).unwrap_or(u16::MAX),
            foundation_limit: settings.foundation_limit() as u16,
        };
        let Some(domain) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        let status = &mut domain.status;
        status.effects = effects;
        status.completed = u16::try_from(work.complete).unwrap_or(u16::MAX);
        status.total = u16::try_from(work.total).unwrap_or(u16::MAX);
        status.planned = planned;
        status.current = current;
        if status.wait == VassalWait::Building && current.count == 0 {
            status.wait = VassalWait::Builders;
        }
    }

    /// A placed job gets credit once, whoever completed it.
    pub(in super::super) fn finish_vassal_job(&mut self, vassal: EntityId, building: EntityId) {
        let Some(job) = self.economy.buildings.get(&building).map(job) else {
            return;
        };
        if let Some(d) = self.economy.vassals.domains.get_mut(&vassal) {
            d.status.finished.finished(job);
        }
    }
}

fn serves_site(actual: BuildingKind, planned: BuildingKind) -> bool {
    match planned {
        BuildingKind::WatchTower => actual.is_tower(),
        BuildingKind::PalisadeWall => actual == BuildingKind::StoneWall || actual.is_gate(),
        BuildingKind::PalisadeGate | BuildingKind::StoneWall => actual == BuildingKind::StoneGate,
        _ => false,
    }
}

pub(super) fn job(b: &crate::GameBuilding) -> VassalJob {
    VassalJob {
        kind: b.kind,
        tile: b.footprint.min,
    }
}
