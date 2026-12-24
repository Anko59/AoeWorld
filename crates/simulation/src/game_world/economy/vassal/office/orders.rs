use super::super::super::placement::distance_squared;
use super::*;
use crate::{Territory, WorksGoal};
use aoe_core::{BridgeSpan, TileLine};

impl GameWorld {
    /// Economy and Army can commission a building from their local Castellan.
    pub fn request_works(&mut self, from: OfficeId, to: OfficeId, intent: Intent) -> bool {
        let allowed = matches!(
            (from.rank, intent.goal),
            (
                OfficeRank::General | OfficeRank::Steward | OfficeRank::Prefect,
                Goal::WorksOrder(WorksGoal::Build(_)),
            )
        );
        if to.rank != OfficeRank::Castellan
            || !allowed
            || intent
                .deadline
                .is_some_and(|deadline| deadline <= self.tick.0)
        {
            return false;
        }
        let Some(source) = self.office(from).filter(|office| office.holder.is_some()) else {
            return false;
        };
        let Some(target) = self.office(to).filter(|office| {
            office.player == source.player && office.territory.province == source.territory.province
        }) else {
            return false;
        };
        if !self.works_order_in_area(target.player, target.territory, intent) {
            return false;
        }
        self.economy.offices.request_works(to, intent, self.tick.0)
    }

    pub fn issue_works_order(
        &mut self,
        player: PlayerId,
        office: OfficeId,
        intent: Intent,
    ) -> bool {
        let Some(record) = self.office(office).filter(|record| record.player == player) else {
            return false;
        };
        let valid = match office.rank {
            OfficeRank::WardenOfTheMarch => self.economy.offices.children(office).any(|child| {
                self.office(child).is_some_and(|office| {
                    self.works_order_in_area(player, office.territory, intent)
                })
            }),
            OfficeRank::Castellan => self.works_order_in_area(player, record.territory, intent),
            OfficeRank::MasterBuilder => self.master_builder_accepts(office, intent),
            _ => false,
        };
        valid && self.economy.offices.direct(player, office, intent)
    }

    fn works_order_in_area(&self, player: PlayerId, territory: Territory, intent: Intent) -> bool {
        let at = intent.at;
        let Some(goal) = works_goal(intent) else {
            return false;
        };
        if !self.castellan_covers(territory, at) {
            return false;
        }
        match goal {
            WorksGoal::Build(kind) => {
                let [side, depth] = self.building_footprint(player, kind);
                let rect = TileRect::from_xywh(at.x, at.y, side, depth);
                kind != BuildingKind::Bridge && self.works_footprint(territory.province, rect)
            }
            WorksGoal::Road { from } => {
                self.castellan_covers(territory, from)
                    && TileLine::new(from, at).is_some_and(|line| {
                        line.tiles()
                            .all(|tile| self.economy.provinces.contains(territory.province, tile))
                    })
            }
            WorksGoal::Bridge { from } => {
                self.castellan_covers(territory, from)
                    && BridgeSpan::new(from, at)
                        .is_some_and(|span| self.works_bridge(territory.province, span))
            }
            WorksGoal::Fortify { toward } => {
                self.config.valid_ground_position(WorldPosition::new(
                    toward.x.saturating_mul(1024),
                    toward.y.saturating_mul(1024),
                )) && at != toward
            }
            WorksGoal::Repair => self
                .building_at_for(player, at)
                .and_then(|id| self.building(id))
                .is_some_and(|b| b.player == player && self.works_building(territory.province, &b)),
        }
    }

    /// The Vassal of `player` at work whose land holds all of `rect`, the
    /// nearest one first.
    pub(in super::super::super) fn vassal_over(
        &self,
        player: PlayerId,
        rect: TileRect,
    ) -> Option<EntityId> {
        self.economy
            .vassals
            .domains
            .iter()
            .filter(|(_, domain)| domain.player == player && domain.status.settings.speed > 0)
            .filter_map(|(&holder, _)| {
                let office = self.office_held_by(OfficeRank::Castellan, holder)?;
                let territory = office.territory;
                (self.castellan_covers(territory, rect.min)
                    && self.works_footprint(territory.province, rect))
                .then(|| (distance_squared(territory.seat, rect.min), holder))
            })
            .min()
            .map(|(_, holder)| holder)
    }

    pub(in super::super) fn castellan_covers(&self, territory: Territory, tile: TileCoord) -> bool {
        let side = VASSAL_RADIUS as u32;
        (0..self.config.width_tiles).contains(&tile.x)
            && (0..self.config.height_tiles).contains(&tile.y)
            && tile.x.abs_diff(territory.seat.x) <= side
            && tile.y.abs_diff(territory.seat.y) <= side
            && self.economy.provinces.contains(territory.province, tile)
    }

    pub(in super::super) fn works_footprint(&self, province: Option<u64>, rect: TileRect) -> bool {
        province.is_none()
            || (rect.min.y..rect.max.y).all(|y| {
                (rect.min.x..rect.max.x).all(|x| {
                    self.economy
                        .provinces
                        .contains(province, TileCoord::new(x, y))
                })
            })
    }

    pub(in super::super) fn works_bridge(&self, province: Option<u64>, span: BridgeSpan) -> bool {
        province.is_none()
            || span.tiles().iter().all(|&tile| {
                self.economy
                    .provinces
                    .at(tile)
                    .is_none_or(|id| Some(id) == province)
            }) && [span.from, span.to]
                .into_iter()
                .all(|tile| self.economy.provinces.contains(province, tile))
    }

    pub(in super::super::super) fn works_building(
        &self,
        province: Option<u64>,
        b: &crate::GameBuilding,
    ) -> bool {
        if let Some(span) = b.bridge_span {
            self.works_bridge(province, span)
        } else {
            self.works_footprint(province, b.footprint)
        }
    }

    pub(super) fn apply_works_order(
        &mut self,
        office: OfficeId,
        holder: EntityId,
        order: Option<Intent>,
    ) {
        let Some(record) = self.office(office) else {
            return;
        };
        let player = record.player;
        let territory = record.territory;
        let order = order.filter(|&order| self.works_order_in_area(player, territory, order));
        let border = record.fortification_order(self.tick.0).and_then(|intent| {
            let WorksGoal::Fortify { toward } = works_goal(intent)? else {
                return None;
            };
            self.castellan_covers(territory, intent.at)
                .then_some((intent.at, toward))
        });
        let Some(domain) = self.economy.vassals.domains.get_mut(&holder) else {
            return;
        };
        if domain.border != border {
            domain.border = border;
            domain.request_replan(self.tick.0);
            domain.network_dirty = true;
            domain.pending = None;
            self.economy.vassals.planning.remove(&holder);
        }
        let Some(intent) = order else { return };
        let Some(goal) = works_goal(intent) else {
            return;
        };
        if domain.status.settings.speed == 0 || matches!(goal, WorksGoal::Fortify { .. }) {
            return;
        }
        let settings = domain.status.settings;
        if self.execute_works_order(player, holder, intent.at, goal, settings) {
            self.economy.offices.finish_works_order(office, intent);
        }
    }

    fn execute_works_order(
        &mut self,
        player: PlayerId,
        holder: EntityId,
        at: TileCoord,
        goal: WorksGoal,
        settings: VassalSettings,
    ) -> bool {
        let existing = self
            .building_at_for(player, at)
            .and_then(|id| self.building(id));
        if let WorksGoal::Repair = goal {
            if let Some(b) = existing.filter(|b| b.player == player && b.is_complete() && b.hp > 0)
            {
                if b.hp < b.max_hp {
                    self.queue_works_repair(b.id, holder);
                }
                return true;
            }
            return false;
        }
        let reserve = settings.reserve([0; 4]);
        let result = match goal {
            WorksGoal::Build(kind) => {
                if let Some(b) = existing
                    .filter(|b| b.player == player && b.kind == kind && b.footprint.min == at)
                {
                    if !b.is_complete() {
                        self.queue_foundations(&[b.id], Some(holder));
                    }
                    return true;
                }
                if !self.vassal_can_spend(player, reserve, self.building_cost(player, kind), 1) {
                    return false;
                }
                self.issue_build(player, &[], kind, at, false)
                    .map(|id| vec![id])
            }
            WorksGoal::Road { from } => {
                let Some(line) = TileLine::new(from, at) else {
                    return false;
                };
                if !self.vassal_can_spend(
                    player,
                    reserve,
                    BuildingKind::Road.rules().cost,
                    line.count() as u32,
                ) {
                    return false;
                }
                self.issue_build_wall(player, &[], BuildingKind::Road, from, at, false)
            }
            WorksGoal::Bridge { from } => {
                let Some(span) = BridgeSpan::new(from, at) else {
                    return false;
                };
                if !self.bridge_site_valid(player, from, at)
                    || !self.vassal_can_spend(
                        player,
                        reserve,
                        BuildingKind::Bridge.rules().cost,
                        span.tiles().len() as u32 - 2,
                    )
                {
                    return false;
                }
                self.issue_build_bridge(player, &[], from, at, false)
                    .map(|id| vec![id])
            }
            WorksGoal::Fortify { .. } | WorksGoal::Repair => return false,
        };
        if let Ok(ids) = result {
            self.record_vassal_decision();
            self.queue_foundations(&ids, Some(holder));
            true
        } else {
            false
        }
    }
}

fn works_goal(intent: Intent) -> Option<WorksGoal> {
    match intent.goal {
        Goal::WorksOrder(goal) => Some(goal),
        _ => None,
    }
}
