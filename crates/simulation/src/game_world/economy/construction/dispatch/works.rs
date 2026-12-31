use super::super::super::vassal::VASSAL_RADIUS;
use super::*;
use crate::{Goal, OfficeRank, WorksGoal};

type DamageKey = (PlayerId, Option<u64>);

#[derive(Debug, Default)]
pub(super) struct Repairs {
    pub(super) pending: BTreeMap<DamageKey, BTreeSet<(u8, EntityId)>>,
    pub(super) queued: BTreeSet<(u8, EntityId)>,
    defences_repaired: u64,
}

/// The order of repairs: the seats, then the defences, then the rest.
fn priority(kind: BuildingKind) -> u8 {
    if kind.is_domain_seat() {
        0
    } else if kind.is_barrier() || kind.is_tower() {
        1
    } else {
        2
    }
}

impl ConstructionDispatch {
    pub(super) fn sites_for_pass(&self, count: usize) -> (Option<EntityId>, Vec<EntityId>) {
        let start = self.cursor.unwrap_or(EntityId(0));
        let mut sites: Vec<_> = self
            .sites
            .range((Excluded(start), Unbounded))
            .chain(self.sites.range(..=start))
            .map(|(&id, _)| id)
            .take(count)
            .collect();
        let cursor = sites.last().copied();
        if !self.repairs.queued.is_empty() {
            // Give damaged defences the first call on crews. Every repair also
            // joins the normal sweep, so a busy or blocked site cannot hide one.
            let selected: BTreeSet<_> = sites.iter().copied().collect();
            sites.extend(
                self.repairs
                    .queued
                    .iter()
                    .take(count)
                    .filter_map(|&(_, id)| (!selected.contains(&id)).then_some(id)),
            );
            sites.sort_by_key(|&id| {
                (0..3)
                    .find(|&rank| self.repairs.queued.contains(&(rank, id)))
                    .unwrap_or(3)
            });
        }
        (cursor, sites)
    }

    /// Whether a Vassal's works hire for the site.
    pub(super) fn is_works(&self, site: EntityId) -> bool {
        self.sites.get(&site).is_some_and(Option::is_some)
    }
}

impl GameWorld {
    pub fn works_defences_repaired(&self) -> u64 {
        self.economy.dispatch.repairs.defences_repaired
    }

    pub(in super::super) fn finish_works_repair(&mut self, site: EntityId) {
        self.forget_works_damage(site);
        let Some(holder) = self.retire_construction_site(site) else {
            return;
        };
        if self.economy.buildings.get(&site).is_some_and(|b| {
            (priority(b.kind) < 2 && b.kind != BuildingKind::TownCenter)
                && self
                    .economy
                    .builders
                    .members
                    .get(&site)
                    .is_some_and(|workers| {
                        workers.iter().any(|id| {
                            self.economy
                                .builders
                                .get(id)
                                .is_some_and(|task| task.works_repair)
                                && self.unit(*id).is_some_and(|unit| {
                                    unit.task == UnitTask::Building
                                        && adjacent(b.footprint, unit.position.tile_floor())
                                })
                        })
                    })
        }) {
            self.economy.dispatch.repairs.defences_repaired += 1;
        }
        self.finish_vassal_job(holder, site);
    }

    fn works_damage_key(&self, b: &crate::GameBuilding) -> DamageKey {
        let tile = b.bridge_span.map_or(b.footprint.min, |span| span.from);
        (b.player, self.economy.provinces.at(tile))
    }

    /// Damage enters the Works queue through the authoritative hit or restore.
    pub(crate) fn note_works_damage(&mut self, site: EntityId) {
        let Some(b) = self.economy.buildings.get(&site).filter(|b| {
            b.is_complete() && b.hp > 0 && b.hp < b.max_hp && b.kind != BuildingKind::FishTrap
        }) else {
            return;
        };
        let key = self.works_damage_key(b);
        let rank = priority(b.kind);
        self.economy
            .dispatch
            .repairs
            .pending
            .entry(key)
            .or_default()
            .insert((rank, site));
    }

    pub(in super::super::super) fn forget_works_damage(&mut self, site: EntityId) {
        if self.economy.dispatch.repairs.pending.is_empty() {
            return;
        }
        let Some(b) = self.economy.buildings.get(&site) else {
            return;
        };
        let key = self.works_damage_key(b);
        if let Some(sites) = self.economy.dispatch.repairs.pending.get_mut(&key) {
            sites.remove(&(priority(b.kind), site));
            if sites.is_empty() {
                self.economy.dispatch.repairs.pending.remove(&key);
            }
        }
    }

    pub(in super::super::super) fn choose_works_repair(
        &mut self,
        holder: EntityId,
        player: PlayerId,
        center: TileCoord,
    ) {
        if self.economy.dispatch.repairs.pending.is_empty() {
            return;
        }
        let province = self.economy.provinces.at(center);
        let target = self
            .economy
            .dispatch
            .repairs
            .pending
            .get(&(player, province))
            .and_then(|sites| {
                sites.iter().find_map(|&(_, site)| {
                    let b = self.economy.buildings.get(&site)?;
                    let distance = distance_squared(center, b.footprint.min);
                    (distance <= (VASSAL_RADIUS as u64).pow(2) && self.works_building(province, b))
                        .then_some(site)
                })
            });
        if let Some(site) = target {
            self.queue_works_repair(site, holder);
        }
    }

    pub(in super::super::super) fn active_works_repairs(
        &self,
        holder: EntityId,
    ) -> impl Iterator<Item = EntityId> + '_ {
        self.economy
            .offices
            .held_by(OfficeRank::Castellan, holder)
            .filter(|_| !self.economy.dispatch.repairs.queued.is_empty())
            .into_iter()
            .flat_map(|parent| self.economy.offices.children(parent))
            .filter_map(|id| {
                let intent = self.office(id)?.works_order(self.tick.0)?;
                matches!(intent.goal, Goal::WorksOrder(WorksGoal::Repair)).then_some(id.anchor)
            })
    }

    pub(in super::super::super) fn queue_works_repair(&mut self, site: EntityId, holder: EntityId) {
        if let Some(b) = self.economy.buildings.get(&site)
            && self
                .economy
                .dispatch
                .repairs
                .queued
                .insert((priority(b.kind), site))
        {
            self.forget_works_damage(site);
            self.queue_foundations(&[site], Some(holder));
        }
    }

    pub(crate) fn restore_construction_site(&mut self, site: EntityId, holder: Option<EntityId>) {
        let Some(b) = self.economy.buildings.get(&site).filter(|b| b.hp > 0) else {
            return;
        };
        if b.is_complete() {
            if b.hp == b.max_hp || holder.is_none() {
                return;
            }
            self.economy
                .dispatch
                .repairs
                .queued
                .insert((priority(b.kind), site));
            self.forget_works_damage(site);
        }
        self.economy.dispatch.sites.insert(site, holder);
    }

    pub(in super::super::super) fn retire_construction_site(
        &mut self,
        site: EntityId,
    ) -> Option<EntityId> {
        self.economy.dispatch.parked.remove(&site);
        let original = self.economy.dispatch.sites.remove(&site).flatten()?;
        let holder = self
            .office(crate::OfficeId::master_builder(site))
            .and_then(|office| self.office(office.parent?))
            .and_then(|office| office.holder);
        if let Some(b) = self.economy.buildings.get(&site) {
            self.economy
                .dispatch
                .repairs
                .queued
                .remove(&(priority(b.kind), site));
        }
        self.economy.offices.retire_master_builder(site);
        Some(holder.unwrap_or(original))
    }
}
