//! Whom a building site can hire: each hiring realm's free villagers by map
//! square, read once a pass on the workers and shared by all its sites. Only
//! those a site of the pass could take are read: most waiting sites have nobody
//! to hire, and used to learn it from a look at every villager of the realm.
use super::*;
use aoe_core::{ChunkCoord, SPATIAL_CHUNK_TILES};

/// Side of a roster square, in tiles.
const SQUARE_TILES: i32 = 16;
const _: () = assert!(SPATIAL_CHUNK_TILES == 2 * SQUARE_TILES);

type Square = (i32, i32);

/// How ready a villager is to leave what it does. The order is the order in
/// which a site takes them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Tier {
    Idle,
    /// A gatherer a Steward manages.
    Managed,
    /// The player's own gatherer.
    Manual,
}

#[derive(Clone, Copy)]
struct Applicant {
    id: EntityId,
    tile: TileCoord,
    steward: Option<EntityId>,
    tier: Tier,
    /// Its Steward found no work for it.
    jobless: bool,
    /// A Vassal's works may take it.
    works: bool,
}

/// What a site asks of the villagers it hires.
pub(super) struct Vacancy {
    pub(super) footprint: TileRect,
    /// Where `reach` is measured from.
    pub(super) target: TileRect,
    pub(super) reach: i32,
    pub(super) works: bool,
    /// The crews are full: only villagers without other work.
    pub(super) jobless_only: bool,
}

/// A chunk can serve several sites. Ordinary sites take villagers from
/// particular squares, works take only those the Steward can spare.
#[derive(Default)]
struct Wanted {
    works: bool,
    ordinary: u8,
}

fn square_bit((x, y): Square) -> u8 {
    1 << (2 * (y & 1) + (x & 1))
}

#[derive(Default)]
pub(super) struct Roster {
    squares: BTreeMap<Square, Vec<Applicant>>,
    /// The roster of the whole realm, which must give every site the same
    /// candidates (`assert_candidates`).
    #[cfg(test)]
    whole: Option<Box<Roster>>,
}

fn square(at: TileCoord) -> Square {
    (at.x.div_euclid(SQUARE_TILES), at.y.div_euclid(SQUARE_TILES))
}

/// The lowest and the highest square of `area`.
fn corners(area: TileRect) -> (Square, Square) {
    let last = TileCoord::new(area.max.x - 1, area.max.y - 1);
    (square(area.min), square(last))
}

impl Roster {
    fn add(&mut self, applicant: Applicant) {
        let square = square(applicant.tile);
        self.squares.entry(square).or_default().push(applicant);
    }

    /// `id` left the square `left`; `now` is what it can be hired for since.
    fn moved(&mut self, id: EntityId, left: Square, now: Option<Applicant>) {
        #[cfg(test)]
        if let Some(whole) = &mut self.whole {
            whole.moved(id, left, now);
        }
        if let Some(square) = self.squares.get_mut(&left) {
            square.retain(|applicant| applicant.id != id);
        }
        if let Some(applicant) = now {
            self.add(applicant);
        }
    }

    #[cfg(test)]
    pub(super) fn ids(&self) -> Vec<EntityId> {
        let mut ids: Vec<_> = self.squares.values().flatten().map(|a| a.id).collect();
        ids.sort_unstable();
        ids
    }
}

impl GameWorld {
    /// The rosters of the realms with a site among `sites` short of builders.
    pub(super) fn hiring_rosters(&self, sites: &[EntityId]) -> BTreeMap<PlayerId, Roster> {
        let mut realms = BTreeMap::<PlayerId, (bool, Vec<(TileRect, bool)>)>::new();
        for b in sites.iter().filter_map(|&id| self.building(id)) {
            let (short, wanted) = realms.entry(b.player).or_default();
            let assigned = self.economy.builders.assigned_count(b.id);
            *short |= assigned < self.automatic_builder_limit(&b);
            wanted.push((b.footprint, self.economy.dispatch.is_works(b.id)));
        }
        realms.retain(|_, (short, _)| *short);
        let hiring: Vec<_> = realms.into_iter().collect();
        let read = parallel::par_map_each(&hiring, |(player, (_, sites))| {
            self.read_roster(*player, sites)
        });
        let players = hiring.into_iter().map(|(player, _)| player);
        players.zip(read).collect()
    }

    /// Every villager of the realm that is free to be hired.
    #[cfg(test)]
    pub(super) fn hiring_roster(&self, player: PlayerId) -> Roster {
        let mut roster = Roster::default();
        for &id in self.economy.villagers.get(&player).into_iter().flatten() {
            if let Some(applicant) = self.applicant(player, id) {
                roster.add(applicant);
            }
        }
        roster
    }

    /// Read each spatial bucket in reach once. Overlapping sites share
    /// applicants. The final choice still sorts by tier, distance and id.
    pub(super) fn read_roster(&self, player: PlayerId, sites: &[(TileRect, bool)]) -> Roster {
        let mut chunks = BTreeMap::<ChunkCoord, Wanted>::new();
        for &(footprint, works) in sites {
            if works {
                let origin = footprint.min;
                let target = TileRect::from_xywh(origin.x, origin.y, 1, 1);
                let area = self.reach_area(target, WORKS_REACH);
                let side = SPATIAL_CHUNK_TILES;
                for y in area.min.y / side..=(area.max.y - 1) / side {
                    for x in area.min.x / side..=(area.max.x - 1) / side {
                        chunks.entry(ChunkCoord { x, y }).or_default().works = true;
                    }
                }
            } else {
                let (low, high) = corners(self.reach_area(footprint, AUTOMATIC_REACH));
                for x in low.0..=high.0 {
                    for y in low.1..=high.1 {
                        let chunk = ChunkCoord { x: x / 2, y: y / 2 };
                        chunks.entry(chunk).or_default().ordinary |= square_bit((x, y));
                    }
                }
            }
        }
        let mut roster = Roster::default();
        for (chunk, wanted) in chunks {
            let Some(ids) = self.chunks.get(&chunk) else {
                continue;
            };
            for &id in ids {
                if self.lookup.bucket_owner(id) != player {
                    continue;
                }
                let unit = &self.units[self.lookup[&id]].state;
                if unit.kind != UnitKind::Villager {
                    continue;
                }
                let near = wanted.ordinary != 0
                    && wanted.ordinary & square_bit(square(unit.position.tile_floor())) != 0;
                if (near || (wanted.works && self.steward_can_spare(id)))
                    && let Some(applicant) = self.applicant(player, id)
                {
                    roster.add(applicant);
                }
            }
        }
        #[cfg(test)]
        {
            roster.whole = Some(Box::new(self.hiring_roster(player)));
        }
        roster
    }

    fn applicant(&self, player: PlayerId, id: EntityId) -> Option<Applicant> {
        let u = &self.units[*self.lookup.get(&id)?].state;
        let tile = u.position.tile_floor();
        if u.hp == 0
            || u.player != player
            || u.kind != UnitKind::Villager
            || u.carried.is_some()
            || u.attack_target.is_some()
            || self.embarked(id)
            || self.economy.builders.contains_key(&id)
            || self.economy.stewards.transfers.contains_key(&id)
            || self.economy.garrison_orders.contains_key(&id)
            || self.steward_has_held_job(id)
            || self.office_danger_at(player, tile)
        {
            return None;
        }
        let gathering = self.economy.gatherers.contains_key(&id);
        let manual = self.economy.stewards.manual.contains(&id);
        let idle = !manual && u.task == UnitTask::Idle && !u.moving && !u.planning && !gathering;
        let steward = self.steward_controller(id);
        let tier = match (idle, gathering, steward) {
            (true, ..) => Tier::Idle,
            (_, true, Some(_)) => Tier::Managed,
            (_, true, None) => Tier::Manual,
            _ => return None,
        };
        // A Vassal's works never take a villager a Steward owns or is walking
        // in, nor one standing in its owner's Steward domain that the Steward
        // has not adopted yet. The one loan is a villager the Steward found no
        // work for: it stays the Steward's meanwhile and returns to its job
        // pass, never to idle elsewhere.
        let jobless = idle && self.steward_found_no_work(id);
        let works = (jobless && steward.is_some()) || !self.steward_claims(player, id, u.position);
        Some(Applicant {
            id,
            tile,
            steward,
            tier,
            jobless,
            works,
        })
    }

    /// Villagers stepped off a footprint (`clear_foundation` reports each once,
    /// with its old place in `previous_position`): their squares may differ.
    pub(super) fn moved_applicants(
        &self,
        rosters: &mut BTreeMap<PlayerId, Roster>,
        moved: &[EntityId],
    ) {
        for &id in moved {
            let Some(unit) = self.unit(id) else {
                continue;
            };
            let Some(roster) = rosters.get_mut(&unit.player) else {
                continue;
            };
            let left = square(unit.previous_position.tile_floor());
            roster.moved(id, left, self.applicant(unit.player, id));
        }
    }

    /// The map within `reach` tiles of `target`.
    fn reach_area(&self, target: TileRect, reach: i32) -> TileRect {
        TileRect::from_xywh(
            target.min.x - reach,
            target.min.y - reach,
            target.width() + 2 * reach,
            target.height() + 2 * reach,
        )
        .clamp(self.config.width_tiles, self.config.height_tiles)
    }

    /// Who of `roster` could take the vacancy: readiness, distance, villager.
    pub(super) fn candidates_for(
        &self,
        roster: &Roster,
        vacancy: &Vacancy,
    ) -> Vec<(Tier, u64, EntityId)> {
        let (target, reach) = (vacancy.target, vacancy.reach);
        let area = self.reach_area(target, reach);
        let (low, high) = corners(area);
        // A works site reaches over 17 by 17 squares, nearly all of them empty.
        (low.0..=high.0)
            .flat_map(|x| roster.squares.range((x, low.1)..=(x, high.1)))
            .flat_map(|(_, applicants)| applicants)
            .filter(|a| {
                area.contains(a.tile)
                    && (a.works || !vacancy.works)
                    && (a.jobless || !vacancy.jobless_only)
            })
            .filter_map(|a| {
                let distance = foundations::footprint_gap(a.tile, target);
                let reach = if a.tier == Tier::Manual {
                    reach.min(MANUAL_REACH)
                } else {
                    reach
                };
                if distance > (reach as u64).pow(2) || self.economy.builders.contains_key(&a.id) {
                    return None;
                }
                let covered = a.steward.is_none_or(|steward| {
                    self.economy.steward_homes[&steward].covers(vacancy.footprint, 1)
                });
                covered.then_some((a.tier, distance, a.id))
            })
            .collect()
    }

    /// The villagers `found` in `roster` are those of the whole realm's.
    #[cfg(test)]
    pub(super) fn assert_candidates(
        &self,
        roster: &Roster,
        vacancy: &Vacancy,
        found: &[(Tier, u64, EntityId)],
    ) {
        let Some(whole) = &roster.whole else {
            return;
        };
        let mut found = found.to_vec();
        let mut everybody = self.candidates_for(whole, vacancy);
        found.sort_unstable();
        everybody.sort_unstable();
        assert!(
            found == everybody,
            "the roster lacks somebody the site at {:?} could hire",
            vacancy.footprint
        );
    }
}
