use super::*;
use crate::WorksGoal;

impl GameWorld {
    pub(super) fn works_march_destinations(&self) -> BTreeMap<PlayerId, BTreeSet<TileCoord>> {
        let mut destinations = BTreeMap::<_, BTreeSet<_>>::new();
        for (&id, army) in self.economy.generals.armies.iter() {
            if army.owner_march.is_some()
                && let (Some(at), Some(unit)) = (army.destination, self.unit(id))
            {
                destinations
                    .entry(unit.player)
                    .or_default()
                    .insert(at.tile_floor());
            }
        }
        destinations
    }

    pub(super) fn master_builder_accepts(&self, site: OfficeId, intent: Intent) -> bool {
        self.building(site.anchor).is_some_and(|b| {
            intent.at == b.footprint.min
                && match intent.goal {
                    Goal::WorksOrder(WorksGoal::Build(kind)) => !b.is_complete() && b.kind == kind,
                    Goal::WorksOrder(WorksGoal::Repair) => b.is_complete() && b.hp < b.max_hp,
                    _ => false,
                }
        })
    }

    pub(in super::super::super) fn master_builder_order(
        &self,
        building: EntityId,
    ) -> Option<(crate::Territory, VassalSettings)> {
        let office = self.office(OfficeId::master_builder(building))?;
        office.works_order(self.tick.0)?;
        let parent = self.office(office.parent?)?;
        let settings = match parent.intent(self.tick.0).map(|intent| intent.goal) {
            Some(Goal::Works(settings)) => settings,
            _ => VassalSettings::default(),
        };
        Some((office.territory, settings))
    }

    pub(in super::super::super) fn open_master_builder(
        &mut self,
        holder: EntityId,
        building: EntityId,
    ) {
        let Some(parent) = self.economy.offices.held_by(OfficeRank::Castellan, holder) else {
            return;
        };
        let Some(b) = self.building(building) else {
            return;
        };
        let (player, tile) = (b.player, b.footprint.min);
        let province = b.bridge_span.map_or_else(
            || self.economy.provinces.at(tile),
            |span| self.economy.provinces.at(span.from),
        );
        let goal = if b.is_complete() {
            WorksGoal::Repair
        } else {
            WorksGoal::Build(b.kind)
        };
        let id = OfficeId::master_builder(building);
        let first = self.office(id).is_none();
        self.economy.offices.found(
            id,
            player,
            crate::Territory {
                seat: tile,
                province,
            },
            None,
            1,
        );
        if self.economy.offices.link(parent, id) {
            self.economy
                .offices
                .send(parent, id, Intent::ongoing(Goal::WorksOrder(goal), tile));
            if first && let WorksGoal::Build(kind) = goal {
                self.economy.offices.feed_outcome(
                    id,
                    self.tick.0,
                    tile,
                    crate::ReportNews::FoundationPlaced(kind),
                );
            }
        }
    }

    pub(in super::super::super) fn master_builder_report(&mut self, building: EntityId) {
        let id = OfficeId::master_builder(building);
        let Some(office) = self.office(id) else {
            return;
        };
        let prior = office.holder;
        let holder = self.economy.builders.first_assigned(building);
        if prior != holder {
            if let Some(holder) = holder {
                self.economy.offices.appoint(id, holder);
            } else {
                self.economy.offices.vacate(id);
            }
        }
        let Some(b) = self.building(building) else {
            return;
        };
        let count = self.economy.builders.assigned_count(building) as u32;
        let mut report = OfficeReport {
            tick: self.tick.0,
            working: count,
            needs: u32::from(count == 0),
            health: u32::from(b.hp),
            progress: if b.is_complete() {
                u32::from(b.hp)
            } else {
                b.work_done as u32
            },
            ..Default::default()
        };
        report.set_alert((prior.is_some() && holder.is_none()).then_some(OfficeAlert::HolderLost));
        self.economy.offices.report(id, report);
    }
}

/// Keep space to assemble at a player's active march destination. The same
/// site stays in the plan and can be funded when the march ends.
pub(in super::super) fn blocks_march(
    site: super::super::plan::Site,
    goals: Option<&BTreeSet<TileCoord>>,
) -> bool {
    let Some(goals) = goals else { return false };
    let footprint = super::super::roads::footprint_of(&site);
    let Some(rect) = site.kind.collision_rect(footprint, false) else {
        return false;
    };
    const CLEARANCE: i32 = 10;
    let assembly = TileRect::from_xywh(
        rect.min.x - CLEARANCE,
        rect.min.y - CLEARANCE,
        rect.width() + 2 * CLEARANCE,
        rect.height() + 2 * CLEARANCE,
    );
    goals
        .range(TileCoord::new(assembly.min.x, i32::MIN)..TileCoord::new(assembly.max.x, i32::MIN))
        .any(|&goal| assembly.contains(goal))
}
