//! Provincial sight is ordinary sight. A lost Outpost, a departing scout
//! and a new road all change the next survey without a second fog map.
use super::*;
use aoe_map::CHUNK_TILES;

const POST: BuildingKind = BuildingKind::Outpost;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Watch {
    Approach,
    Road,
    Border,
    Interior,
}

/// Spread long roads and large provinces over visits, interleaving the
/// samples so a long road is watched along its length from the start.
fn sample<T>(items: &[T], turn: usize) -> impl Iterator<Item = &T> {
    let phases = items.len().div_ceil(CHUNK_TILES as usize).max(1);
    items.iter().skip(turn % phases).step_by(phases)
}

impl GameWorld {
    fn dark_ground(
        &self,
        office: &Office,
        province: u64,
        work: &mut u64,
    ) -> (Vec<(Watch, TileCoord)>, bool) {
        let player = office.player;
        let atlas = &self.economy.provinces;
        let Some(land) = atlas.settlement(province) else {
            return (Vec::new(), false);
        };
        let turn = self.governor_turn();
        let mut targets = Vec::new();
        let mut unseen = false;
        let mut consider = |priority, at: TileCoord| {
            *work += 1;
            let unknown = match self.visibility(player, at) {
                TileVisibility::Visible => return,
                TileVisibility::Explored => false,
                TileVisibility::Unexplored if self.explored_chunk_at(player, at) => true,
                TileVisibility::Unexplored => {
                    unseen = true;
                    return;
                }
            };
            targets.push((
                unknown,
                priority,
                distance(office.territory.seat, at),
                at.y,
                at.x,
            ));
        };
        for (_, crossing) in sample(atlas.crossings(province), turn) {
            consider(Watch::Approach, crossing.from);
        }
        let mut roads = 0;
        for kind in [BuildingKind::Bridge, BuildingKind::Road] {
            if let Some(ids) = self.economy.dropoffs.get(&(player, kind)) {
                for &id in sample(ids, turn) {
                    roads += 1;
                    if let Some(b) = self.economy.buildings.get(&id)
                        && b.is_complete()
                        && (kind == BuildingKind::Bridge
                            || atlas.at(b.footprint.min) == Some(province))
                    {
                        // Even a lone road tile gives a sliver of sight.
                        // Watch its approaches, not the lit paving itself.
                        let ends = b.bridge_span.map_or([Some(b.footprint.min), None], |span| {
                            [Some(span.from), Some(span.to)]
                        });
                        for at in ends.into_iter().flatten() {
                            for (dx, dy) in [(0, 4), (0, -4), (4, 0), (-4, 0)] {
                                let tile = TileCoord::new(at.x + dx, at.y + dy);
                                if atlas.at(tile) == Some(province) {
                                    consider(Watch::Road, tile);
                                }
                            }
                        }
                    }
                }
            }
        }
        for &at in sample(&land.borders, turn) {
            consider(Watch::Border, at);
        }
        // A rotating point as well as the centre catches gaps between
        // discs, and reaches the edge of a partly explored first chunk.
        let phases = land.centres.len().div_ceil(CHUNK_TILES as usize).max(1);
        let sweep = turn / phases;
        for &at in sample(&land.centres, turn) {
            if atlas.at(at) == Some(province) {
                consider(Watch::Interior, at);
            }
            let tile = TileCoord::new(
                at.x - CHUNK_TILES / 2 + (sweep % 4) as i32 * 8 + 4,
                at.y - CHUNK_TILES / 2 + (sweep / 4 % 4) as i32 * 8 + 4,
            );
            if atlas.at(tile) == Some(province) {
                consider(Watch::Interior, tile);
            }
        }
        *work += roads;
        targets.sort_unstable();
        targets.dedup();
        // Always try the highest priority target. If a river or an
        // occupation blocks it, rotate the remaining detailed probes.
        let (first, rest) = targets.split_at(targets.len().min(1));
        let targets = first
            .iter()
            .chain(sample(rest, turn))
            .copied()
            .map(|(_, kind, _, y, x)| (kind, TileCoord::new(x, y)))
            .collect();
        (targets, unseen)
    }

    pub(super) fn watch_province(
        &self,
        office: &Office,
        province: u64,
        sites: &Sites,
        plan: &mut Plan,
    ) {
        let player = office.player;
        if self.fog_disabled()
            || plan
                .actions
                .iter()
                .any(|a| matches!(a, Action::Build(..) | Action::Resume(..)))
        {
            return;
        }
        for id in self.economy.foundations.provincial_sites(player, POST) {
            plan.work += 1;
            if let Some(b) = self.economy.buildings.get(&id)
                && self.economy.provinces.at(b.footprint.min) == Some(province)
            {
                self.resume_provincial_work(player, sites, b.id, plan);
                return;
            }
        }
        let (targets, unseen) = self.dark_ground(office, province, &mut plan.work);
        let Some(&(_, first)) = targets.first() else {
            if unseen {
                plan.stop(GovernorWork::Outpost, GovernorStop::Unexplored);
            }
            return;
        };
        if let Err(stop) = self.can_found(player, POST) {
            plan.stop(GovernorWork::Outpost, stop);
            return;
        }
        let mut crew = self.governor_crew(player, sites, first, &mut plan.work);
        if crew.is_empty() {
            plan.stop(GovernorWork::Outpost, GovernorStop::NoBuilder);
            return;
        }
        let Some(state) = self.player_economy(player) else {
            return;
        };
        let (_, base) = self.building_age_stats(player, POST, state.age);
        let sight = i32::from(self.team_building_sight(player, POST, base));
        let turn = self.governor_turn();
        let mut stop = GovernorStop::NoGround;
        for (priority, at) in targets {
            // Search beside a road or pass too. On the frontier the
            // Outpost must stand on known ground and see the dark tile.
            let adjacent =
                [(1, 0), (0, 1), (-1, 0), (0, -1)].map(|(x, y)| TileCoord::new(at.x + x, at.y + y));
            let spot = std::iter::once(at)
                .chain(adjacent)
                .chain(site::around(at, turn).skip(1))
                .filter(|&tile| priority != Watch::Approach || distance(tile, at) >= 4 * 4);
            for tile in spot.filter(|&tile| distance(tile, at) <= sight * sight) {
                plan.work += 1;
                let Some(area) = self.governor_site(player, province, POST, tile) else {
                    continue;
                };
                if let Some(id) = crew.builder(self, player, area, &mut plan.work) {
                    plan.actions
                        .push(Action::Build(POST, area.min, Some(id), false));
                    return;
                }
                stop = GovernorStop::NoBuilder;
            }
        }
        plan.stop(GovernorWork::Outpost, stop);
    }
}
