//! Automatic settlement on the Governor's five-second cadence.
use super::*;

const SPACING: i32 = 64;
/// Villagers without a place, a quarter of a domain, are worth one more Steward.
const SURPLUS: usize = 25;
/// How far from its Castle a standing Vassal is found and sent in.
const NEAR_VASSAL_TILES: i32 = 24;

/// A district needs both land and resources. Count the last partial district
/// so even a small settled province can maintain its first Steward.
pub(super) fn capacity(area: u32, stock: [u64; 4]) -> usize {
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
        let staff = if crowded {
            target.max(seats.len() + surplus.div_ceil(most))
        } else {
            target
        };
        // Keep a busy queue or a foundation in the coverage plan. Neither
        // should cause a duplicate foundation next door.
        while seats.len() < staff {
            plan.work += sites.towns.len() as u64;
            let Some(town) = sites
                .towns
                .iter()
                .filter(|t| !t.reserved)
                .map(|t| (separation(t.at, &seats), t))
                .filter(|(gap, t)| *gap >= SPACING * SPACING || (crowded && t.complete))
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
        plan.report.needs = staff.saturating_sub(plan.report.working as usize) as u32;
        if seats.len() < target
            && sites.towns.iter().all(|t| t.complete)
            && self
                .check_buildable(office.player, BuildingKind::TownCenter, 1)
                .is_ok()
        {
            let at = atlas.seat(province).unwrap_or(office.territory.seat);
            // A new foundation must also clear the unstaffed towns in a cluster.
            let towns: Vec<_> = sites.towns.iter().map(|t| t.at).collect();
            let mut candidates = Vec::new();
            for &tile in &land.centres {
                plan.work += 1;
                let gap = separation(tile, &towns);
                candidates.push((gap, tile));
            }
            candidates.sort_by_key(|&(gap, tile)| (std::cmp::Reverse(gap), tile.y, tile.x));
            let anchors = seats
                .is_empty()
                .then_some(at)
                .into_iter()
                .chain(seats.is_empty().then_some(office.territory.seat))
                .chain(candidates.into_iter().map(|(_, tile)| tile));
            if let Some(action) = self.town_site(
                office.player,
                province,
                anchors,
                Some(&towns),
                &mut plan.work,
            ) {
                plan.actions.insert(0, action);
            }
        }
        if usize::from(sites.vassals) < GOVERNOR_VASSALS
            && let Some(castle) = sites.castle
        {
            // A Vassal of the realm standing near the Castle is sent in before a
            // new one is paid for; one already walking in counts as seated.
            match self.loose_vassal(office.player, castle, &mut plan.work) {
                Some((_, true)) => {}
                Some((vassal, false)) => plan.actions.push(Action::Garrison(vassal, castle)),
                None if target >= 2 && sites.towns.iter().any(|t| t.complete) => {
                    plan.actions
                        .push(Action::Train(castle, UnitKind::Vassal, false));
                }
                None => {}
            }
        }
    }

    /// The lowest-id Vassal of `player` within `NEAR_VASSAL_TILES` of the Castle and
    /// whether it is already walking into a building: one local bucket query on the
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
        let walking = self.economy.garrison_orders.contains_key(&id);
        Some((id, walking))
    }

    /// A free 4 x 4 site for a Town Center around `near`, inside the province
    /// and on ground the realm has explored.
    pub(super) fn town_site(
        &self,
        player: PlayerId,
        province: u64,
        anchors: impl IntoIterator<Item = TileCoord>,
        seats: Option<&[TileCoord]>,
        work: &mut u64,
    ) -> Option<Action> {
        // Ordinary foundation dispatch is local. Send a specific available
        // villager to this outpost, leaving player orders and other crews alone.
        // Global path reachability is not a substitute for an available builder:
        // automatic expansion and direct orders with a free worker both name one.
        let mut workers = Vec::new();
        for &id in self.economy.villagers.get(&player).into_iter().flatten() {
            *work += 1;
            let Some(u) = self.unit(id) else { continue };
            let gathering =
                self.economy.gatherers.contains_key(&id) || u.task == crate::UnitTask::Farming;
            if u.hp > 0
                && !self.embarked(id)
                && !self.excluded_from_hiring(id)
                && !self.economy.builders.contains_key(&id)
                && !self.steward_has_held_job(id)
                && !self.economy.stewards.transfers.contains_key(&id)
                && !self.economy.garrison_orders.contains_key(&id)
                && u.carried.is_none()
                && u.attack_target.is_none()
                && (gathering || (u.task == crate::UnitTask::Idle && !u.moving && !u.planning))
            {
                workers.push((gathering, u.position.tile_floor(), id));
            }
        }
        if workers.is_empty() && seats.is_some() {
            return None;
        }

        let [side, depth] = self.building_footprint(player, BuildingKind::TownCenter);
        let rings = [0, 4, 8, 12, 16, 24];
        let offsets = [
            (0, 0),
            (1, 0),
            (0, 1),
            (-1, 0),
            (0, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
            (-1, -1),
        ];
        anchors
            .into_iter()
            .flat_map(|near| {
                rings
                    .into_iter()
                    .flat_map(move |d| {
                        offsets
                            .into_iter()
                            .filter(move |&o| d > 0 || o == (0, 0))
                            .map(move |o| (d, o))
                    })
                    .map(move |(d, (x, y))| TileCoord::new(near.x + x * d, near.y + y * d))
            })
            .find_map(|site| {
                *work += 1;
                let area = aoe_core::TileRect::from_xywh(site.x, site.y, side, depth);
                let valid = area.valid(self.config.width_tiles, self.config.height_tiles)
                    && seats.is_none_or(|towns| separation(site, towns) >= SPACING * SPACING)
                    && (area.min.y..area.max.y).all(|y| {
                        (area.min.x..area.max.x).all(|x| {
                            let tile = TileCoord::new(x, y);
                            self.economy.provinces.at(tile) == Some(province)
                                && self.visibility(player, tile) != TileVisibility::Unexplored
                        })
                    })
                    && self
                        .validate_building_placement(player, BuildingKind::TownCenter, site)
                        .is_ok();
                if !valid {
                    return None;
                }
                // Preserve a direct royal order's local-dispatch fallback when
                // every villager is busy. Automatic expansion never uses it.
                if workers.is_empty() {
                    return Some(Action::Build(site, None));
                }
                workers.sort_unstable_by_key(|&(busy, at, id)| (busy, distance(at, site), id));
                workers.iter().find_map(|&(_, _, id)| {
                    *work += 1;
                    self.validate_builders_reach(player, &[id], area)
                        .ok()
                        .map(|()| Action::Build(site, Some(id)))
                })
            })
    }
}
