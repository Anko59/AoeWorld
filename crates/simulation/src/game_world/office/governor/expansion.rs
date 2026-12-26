//! Automatic settlement on the Governor's five-second cadence.
use super::*;

pub(super) const SPACING: i32 = 64;
/// Villagers without a place, a quarter of a domain, are worth one more Steward.
const SURPLUS: usize = 25;
/// How far from its Castle a standing Vassal is found and sent in.
const NEAR_VASSAL_TILES: i32 = 24;

/// A district needs both land and resources. Count the last partial district
/// so even a small settled province can maintain its first Steward.
pub(super) fn capacity(area: u32, stock: [u64; 4]) -> usize {
    let resources = stock.into_iter().fold(0u64, u64::saturating_add);
    u64::from(area.div_ceil(25_000)).min(resources.div_ceil(10_000)) as usize
}

pub(super) fn separation(at: TileCoord, seats: &[TileCoord]) -> i32 {
    seats
        .iter()
        .map(|&s| distance(s, at))
        .min()
        .unwrap_or(i32::MAX)
}

impl GameWorld {
    pub(super) fn expand_province(
        &self,
        office: &Office,
        province: u64,
        sites: &Sites,
        plan: &mut Plan,
    ) {
        let atlas = &self.economy.provinces;
        let Some(land) = atlas.settlement(province) else {
            return;
        };
        let target = capacity(land.area, land.resources);
        let mut seats: Vec<_> = sites
            .towns
            .iter()
            .filter(|t| t.reserved)
            .map(|t| t.at)
            .collect();
        // The villagers its Stewards have no place for get another one, at a
        // Town Center that stands already, however near: the ground is split by
        // the walk, so it takes over those around it. No town is founded for
        // them, and only the Town Centers there are limit how many Stewards
        // they get. One in training or walking in takes up its share before
        // the next is asked.
        let stewards = sites.towns.iter().filter_map(|t| t.steward);
        let coming = sites
            .towns
            .iter()
            .filter(|t| t.reserved && t.steward.is_none());
        let most = crate::STEWARD_RULES.max_villagers;
        let surplus = self
            .steward_surplus(stewards)
            .saturating_sub(coming.count() * most);
        let crowded = surplus >= SURPLUS;
        // A royal appointment or surplus workers can put several managers
        // in one district. They serve the people there, not the distant land.
        let mut districts = Vec::new();
        for &at in &seats {
            if districts.len() == target {
                break;
            }
            if separation(at, &districts) >= SPACING * SPACING {
                districts.push(at);
            }
        }
        let mut missing = target - districts.len();
        let additional = if crowded { surplus.div_ceil(most) } else { 0 };
        let staff = seats.len() + missing.max(additional);
        // Keep a busy queue or a foundation in the coverage plan. Neither
        // should cause a duplicate foundation next door.
        while seats.len() < staff {
            plan.work += sites.towns.len() as u64;
            let Some((gap, town)) = sites
                .towns
                .iter()
                .filter(|t| !t.reserved)
                .map(|t| (separation(t.at, &seats), t))
                .filter(|(gap, t)| *gap >= SPACING * SPACING || (crowded && t.complete && *gap > 0))
                .max_by_key(|&(gap, t)| {
                    (
                        gap,
                        std::cmp::Reverse((distance(t.at, office.territory.seat), t.id)),
                    )
                })
            else {
                if missing == 0 {
                    plan.stop(GovernorWork::Steward, GovernorStop::NoTownCenter);
                }
                break;
            };
            if gap >= SPACING * SPACING {
                missing = missing.saturating_sub(1);
            }
            seats.push(town.at);
            if town.complete && town.can_train {
                plan.actions
                    .push(Action::Train(town.id, UnitKind::Steward, false));
            } else if town.complete {
                plan.stop(GovernorWork::Steward, GovernorStop::QueueFull);
            }
        }
        plan.report.needs = staff.saturating_sub(plan.report.working as usize) as u32;
        // A town that lacks only money or a free villager comes before a Vassal.
        let mut waiting = false;
        if let Some(town) = sites.towns.iter().find(|t| !t.complete) {
            self.resume_provincial_work(office.player, sites, town.id, plan);
        } else if missing > 0 {
            let site = self
                .can_found(office.player, BuildingKind::TownCenter)
                .and_then(|()| self.town_site(office, province, sites, None, &mut plan.work));
            waiting = matches!(
                site,
                Err(GovernorStop::NoBuilder | GovernorStop::Short(_) | GovernorStop::Kept(_))
            );
            plan.attempt(GovernorWork::TownCenter, site);
        }
        // A pair of districts supports a Vassal. Fill the Castle furthest
        // from existing works first, including those already on their way.
        if usize::from(sites.vassals) >= target / 2 {
            return;
        }
        if !sites.towns.iter().any(|t| t.complete) {
            plan.stop(GovernorWork::Vassal, GovernorStop::NoTownCenter);
        } else {
            let staffed: Vec<_> = sites
                .castles
                .iter()
                .filter(|c| c.reserved)
                .map(|c| c.at)
                .collect();
            let castle = sites
                .castles
                .iter()
                .filter(|c| c.available)
                .max_by_key(|c| (separation(c.at, &staffed), std::cmp::Reverse(c.id)));
            if let Some(castle) = castle {
                match self.loose_vassal(office.player, castle.id, &mut plan.work) {
                    Some((_, true)) => {}
                    Some((vassal, false)) => plan.actions.push(Action::Garrison(vassal, castle.id)),
                    None => match self.vassal_beside_town(office.player) {
                        Err(stop) if waiting => plan.stop(GovernorWork::Vassal, stop),
                        _ => plan
                            .actions
                            .push(Action::Train(castle.id, UnitKind::Vassal, false)),
                    },
                }
            } else if sites.castles.iter().any(|c| !c.reserved) {
                plan.stop(GovernorWork::Vassal, GovernorStop::QueueFull);
            } else {
                plan.stop(GovernorWork::Vassal, GovernorStop::NoCastle);
            }
        }
    }

    /// The lowest-id Vassal of `player` within `NEAR_VASSAL_TILES` of the Castle and
    /// whether it is already walking somewhere: one local bucket query on the
    /// Governor's own visit.
    fn loose_vassal(
        &self,
        player: PlayerId,
        castle: EntityId,
        work: &mut u64,
    ) -> Option<(EntityId, bool)> {
        let at = self.building(castle)?.footprint;
        let (width, height) = (self.config.width_tiles, self.config.height_tiles);
        let (x0, y0) = (
            (at.min.x - NEAR_VASSAL_TILES).max(0),
            (at.min.y - NEAR_VASSAL_TILES).max(0),
        );
        let (x1, y1) = (
            (at.max.x + NEAR_VASSAL_TILES).min(width),
            (at.max.y + NEAR_VASSAL_TILES).min(height),
        );
        let mut found: Option<EntityId> = None;
        self.visit_units_in_rect(
            aoe_core::TileRect::from_xywh(x0, y0, x1 - x0, y1 - y0),
            |unit| {
                *work += 1;
                if unit.kind == UnitKind::Vassal
                    && unit.player == player
                    && unit.hp > 0
                    && found.is_none_or(|prior| unit.id < prior)
                {
                    found = Some(unit.id);
                }
            },
        );
        let id = found?;
        // One on a march of the owner's is neither called back nor replaced by a new one.
        let walking = self.economy.garrison_orders.contains_key(&id)
            || self.unit(id).is_some_and(|u| u.moving || u.planning);
        Some((id, walking))
    }
}
