//! Whom a building site can hire: each hiring realm's free villagers by map
//! square, read once a pass on the workers and shared by all its sites.
use super::*;

/// Side of a roster square, in tiles.
const SQUARE_TILES: i32 = 16;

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

#[derive(Default)]
pub(super) struct Roster(BTreeMap<(i32, i32), Vec<Applicant>>);

fn square(at: TileCoord) -> (i32, i32) {
    (at.x.div_euclid(SQUARE_TILES), at.y.div_euclid(SQUARE_TILES))
}

impl Roster {
    fn add(&mut self, applicant: Applicant) {
        let square = square(applicant.tile);
        self.0.entry(square).or_default().push(applicant);
    }
}

impl GameWorld {
    /// The rosters of the realms with a site among `sites` short of builders.
    pub(super) fn hiring_rosters(&self, sites: &[EntityId]) -> BTreeMap<PlayerId, Roster> {
        let hiring: BTreeSet<PlayerId> = sites
            .iter()
            .filter_map(|&id| self.building(id))
            .filter(|b| {
                self.economy.builders.assigned_count(b.id) < self.automatic_builder_limit(b)
            })
            .map(|b| b.player)
            .collect();
        let hiring: Vec<_> = hiring.into_iter().collect();
        let read = parallel::par_map_each(&hiring, |&player| self.hiring_roster(player));
        hiring.into_iter().zip(read).collect()
    }

    pub(super) fn hiring_roster(&self, player: PlayerId) -> Roster {
        let mut roster = Roster::default();
        let villagers = self.economy.villagers.get(&player);
        for &id in villagers.into_iter().flatten() {
            if let Some(applicant) = self.applicant(player, id) {
                roster.add(applicant);
            }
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
            if let Some(square) = roster.0.get_mut(&left) {
                square.retain(|applicant| applicant.id != id);
            }
            if let Some(applicant) = self.applicant(unit.player, id) {
                roster.add(applicant);
            }
        }
    }

    /// Who of `roster` could take the vacancy: readiness, distance, villager.
    pub(super) fn candidates_for(
        &self,
        roster: &Roster,
        vacancy: &Vacancy,
    ) -> Vec<(Tier, u64, EntityId)> {
        let (target, reach) = (vacancy.target, vacancy.reach);
        let area = TileRect::from_xywh(
            target.min.x - reach,
            target.min.y - reach,
            target.width() + 2 * reach,
            target.height() + 2 * reach,
        )
        .clamp(self.config.width_tiles, self.config.height_tiles);
        let low = square(area.min);
        let high = square(TileCoord::new(area.max.x - 1, area.max.y - 1));
        (low.1..=high.1)
            .flat_map(|y| (low.0..=high.0).map(move |x| (x, y)))
            .filter_map(|at| roster.0.get(&at))
            .flatten()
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
                let covered = a.steward.is_none_or(|steward| {
                    self.economy.steward_homes[&steward].covers(vacancy.footprint, 1)
                });
                // An earlier site of this pass may have hired it.
                (distance <= (reach as u64).pow(2)
                    && covered
                    && !self.economy.builders.contains_key(&a.id))
                .then_some((a.tier, distance, a.id))
            })
            .collect()
    }
}
