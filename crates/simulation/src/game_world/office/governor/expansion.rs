//! Automatic settlement on the Governor's five-second cadence.
use super::*;

const SPACING: i32 = 64;

/// A district needs both land and resources. Count the last partial district
/// so even a small settled province can maintain its first Steward.
fn capacity(area: u32, stock: [u64; 4]) -> usize {
    let resources = stock.into_iter().fold(0u64, u64::saturating_add);
    u64::from(area.div_ceil(25_000))
        .min(resources.div_ceil(10_000))
        .min(GOVERNOR_STEWARDS as u64) as usize
}

fn separation(at: TileCoord, seats: &[TileCoord]) -> i32 {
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
        // Keep a busy queue or a foundation in the coverage plan. Neither
        // should cause a duplicate foundation next door.
        while seats.len() < target {
            plan.work += sites.towns.len() as u64;
            let Some(town) = sites
                .towns
                .iter()
                .filter(|t| !t.reserved)
                .map(|t| (separation(t.at, &seats), t))
                .filter(|(gap, _)| *gap >= SPACING * SPACING)
                .max_by_key(|&(gap, t)| {
                    (
                        gap,
                        std::cmp::Reverse((distance(t.at, office.territory.seat), t.id)),
                    )
                })
                .map(|(_, t)| t)
            else {
                break;
            };
            seats.push(town.at);
            if town.complete && town.queue_free {
                plan.actions
                    .push(Action::Train(town.id, UnitKind::Steward, false));
            }
        }
        plan.report.needs = target.saturating_sub(plan.report.working as usize) as u32;
        if seats.len() < target
            && sites.towns.iter().all(|t| t.complete)
            && self
                .check_buildable(office.player, BuildingKind::TownCenter, 1)
                .is_ok()
        {
            let at = atlas.seat(province).unwrap_or(office.territory.seat);
            let player = office.player;
            // A new foundation must also clear the unstaffed towns in a cluster.
            let towns: Vec<_> = sites.towns.iter().map(|t| t.at).collect();
            let mut candidates = Vec::new();
            for &tile in &land.centres {
                plan.work += 1;
                let gap = separation(tile, &towns);
                if gap >= SPACING * SPACING
                    && self.visibility(player, tile) != TileVisibility::Unexplored
                {
                    candidates.push((gap, tile));
                }
            }
            candidates.sort_by_key(|&(gap, tile)| (std::cmp::Reverse(gap), tile.y, tile.x));
            let anchors = seats
                .is_empty()
                .then_some(at)
                .into_iter()
                .chain(seats.is_empty().then_some(office.territory.seat))
                .chain(candidates.into_iter().map(|(_, tile)| tile));
            // The outermost site can be across water. Don't keep submitting
            // an unreachable foundation while closer sites go unused.
            let [width, height] = self.building_footprint(player, BuildingKind::TownCenter);
            if let Some(site) = anchors
                .filter_map(|near| self.town_site(player, province, near, &towns))
                .find(|site| {
                    let area = aoe_core::TileRect::from_xywh(site.x, site.y, width, height);
                    self.validate_foundation_reach(player, &[], area).is_ok()
                })
            {
                plan.actions
                    .insert(0, Action::Build(BuildingKind::TownCenter, site));
            }
        }
        if target >= 2
            && sites.towns.iter().any(|t| t.complete)
            && usize::from(sites.vassals) < GOVERNOR_VASSALS
            && let Some(castle) = sites.castle
        {
            plan.actions
                .push(Action::Train(castle, UnitKind::Vassal, false));
        }
    }
}

pub(super) fn spaced(site: TileCoord, seats: &[TileCoord]) -> bool {
    separation(site, seats) >= SPACING * SPACING
}
