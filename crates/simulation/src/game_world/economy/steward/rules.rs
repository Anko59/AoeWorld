//! Deterministic Steward rules, independent of machine speed and wall time.
//! The per-visit counts of orders (64), resource searches (8) and site checks
//! (32) are gone: orders, searches and site checks follow the visit's idle
//! villagers and missing camps. Bounds that remain: support actions (training,
//! houses, farm repair) run only while fewer than 2 orders were
//! issued this visit (`support_available`); each search funds a fixed node
//! allowance (`node_credits`, 1,608 nodes) for the finder and cached offers;
//! a census or building sweep visits at most 1,024 units and 2,048 buildings
//! per visit, and runs only after activation or a zone change.
use crate::EconomyError;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StewardRules {
    pub radius_tiles: i32,
    pub max_villagers: usize,
    /// Reference ticks between two visits of one domain (`WorldConfig::ticks`):
    /// one second, whatever the number of domains in the world.
    pub period_ticks: u64,
    /// Reference ticks a domain may go without a full visit. Between full
    /// visits its due turn costs a look at its villagers: it is visited only
    /// when one waits for work (#978).
    pub full_visit_ticks: u64,
    /// Minimum productive job tenure before a shortage rebalance.
    pub worker_dwell_seconds: u64,
    pub unit_visits_per_domain: usize,
    pub building_visits_per_domain: usize,
}
pub const STEWARD_RULES: StewardRules = StewardRules {
    radius_tiles: 100,
    max_villagers: 100,
    period_ticks: 20,
    full_visit_ticks: 60,
    worker_dwell_seconds: 20,
    unit_visits_per_domain: 1_024,
    building_visits_per_domain: 2_048,
};
/// What a Steward orders, as the counters name it (`ERRANDS`).
#[derive(Clone, Copy, Debug)]
pub(super) enum Errand {
    Gather,
    Farm,
    /// Work on a building that already stands.
    Construct,
    /// A new building.
    Build,
    /// A walk to another town.
    Transfer,
    /// Training, deliveries, reseeding and pulling down.
    Other,
}
impl Errand {
    pub(super) fn at(target: super::super::gathering::WorkTarget) -> Self {
        match target {
            super::super::gathering::WorkTarget::Farm(_) => Self::Farm,
            _ => Self::Gather,
        }
    }
}
/// The names of `Errand`, in its order.
pub(crate) const ERRANDS: [&str; 6] = ["gather", "farm", "construct", "build", "transfer", "other"];

/// Why the game refused an order to found a building or to work a Farm, as the
/// counters name it: no way there, too dear, not here (the ground is taken, the
/// Farm has its farmer, an enemy is near), or anything else.
pub(crate) const ORDER_REFUSALS: [&str; 4] = ["no_way", "too_dear", "not_here", "other"];
fn refusal(why: &EconomyError) -> usize {
    match why {
        EconomyError::Movement(_) => 0,
        EconomyError::InsufficientResources => 1,
        EconomyError::InvalidFootprint
        | EconomyError::UnexploredFootprint
        | EconomyError::FarmUnavailable => 2,
        _ => 3,
    }
}

/// Counts for the most recent tick, including refused command attempts.
/// Ordinary movement/pathfinding retains its own shared simulation budgets.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StewardWork {
    pub domains: usize,
    pub unit_visits: usize,
    pub building_visits: usize,
    pub orders: usize,
    /// By errand (`ERRANDS`): the orders sent, and those the game refused.
    pub errands: [[usize; 2]; ERRANDS.len()],
    /// The refused Farm orders and those for a new building, by reason
    /// (`ORDER_REFUSALS`).
    pub(crate) refusals: [[usize; ORDER_REFUSALS.len()]; 2],
    pub resource_searches: usize,
    /// Candidate block lists inspected by the Steward's local queries/discovery.
    pub resource_blocks: usize,
    pub timber_chunks: usize,
    pub timber_checks: usize,
    /// Every finder list/cache entry inspected, including rejected/depleted nodes.
    /// Cold list generation (starting history and 64 terrain probes) and
    /// ordinary command admission retain their existing separate work bounds.
    pub resource_nodes: usize,
    pub site_checks: usize,
}
impl StewardWork {
    /// Counts an order and whether the game accepted it, which it returns.
    pub(super) fn order(&mut self, errand: Errand, accepted: bool) -> bool {
        self.orders += 1;
        let [sent, refused] = &mut self.errands[errand as usize];
        *sent += 1;
        *refused += usize::from(!accepted);
        accepted
    }
    /// Notes why the game refused an order to found a building.
    pub(super) fn founded<T>(&mut self, sent: &Result<T, EconomyError>) {
        if let Err(why) = sent {
            self.refusals[1][refusal(why)] += 1;
        }
    }
    /// The same for an order to work a Farm.
    pub(super) fn farmed(&mut self, sent: &Result<(), EconomyError>) {
        if let Err(why) = sent {
            self.refusals[0][refusal(why)] += 1;
        }
    }
}
#[derive(Default)]
pub(super) struct Budget {
    pub orders: usize,
    /// Those of them the game carried out.
    accepted: usize,
    pub searches: usize,
    pub sites: usize,
    node_credits: usize,
    /// Work this visit knew of and had no order left for.
    pub unfinished: bool,
    /// The wood the cheapest building costs that it wanted and could not pay.
    pub wood_for: Option<u32>,
}
impl Budget {
    /// `StewardWork::order`, within a visit. A visit issues one per event it
    /// handles (an idle villager, a missing camp or farm), never up to a fixed
    /// count.
    pub fn order(&mut self, work: &mut StewardWork, errand: Errand, accepted: bool) -> bool {
        self.orders += 1;
        self.accepted += usize::from(accepted);
        work.order(errand, accepted)
    }
    pub fn search(&mut self, work: &mut StewardWork) {
        self.searches += 1;
        // A fixed finder visits at most 25 lists of 64 nodes, plus 8 cache checks.
        self.node_credits += 1_608;
        work.resource_searches += 1;
    }
    /// Failed productive probes are bounded too, even with no admitted order.
    pub fn support_available(&self) -> bool {
        self.orders < 2
    }
    /// A building waits for wood alone: the store calls the town back for it.
    pub fn lacks_wood(&mut self, cost: u32) {
        self.wood_for = Some(self.wood_for.map_or(cost, |least| least.min(cost)));
    }
    /// The same for work that is known to wait. It is left for a next visit
    /// soon when this one has given its orders and the game carried one out.
    /// When it refused them all, it would refuse them again seconds later: the
    /// town then waits for a worker's event or its next audit.
    pub fn support_wanted(&mut self) -> bool {
        self.unfinished |= !self.support_available() && self.accepted > 0;
        self.support_available()
    }
    /// Reuse unused finder allowance without granting another map query.
    pub fn inspect(&mut self, work: &mut StewardWork, count: usize) -> bool {
        if count > self.node_credits {
            return false;
        }
        self.node_credits -= count;
        work.resource_nodes += count;
        true
    }
    /// Each fresh bounded query funds its own finder and cache inspection.
    pub fn queried_nodes(&mut self, work: &mut StewardWork, count: usize) {
        assert!(
            self.inspect(work, count),
            "bounded finder exceeded its allowance"
        );
    }
    pub fn site(&mut self, work: &mut StewardWork) {
        self.sites += 1;
        work.site_checks += 1;
    }
}
/// Kingdom default weights for food, wood, gold and stone (45:30:15:10).
pub const DEFAULT_MIX: [u8; 4] = [45, 30, 15, 10];

/// Owner-set controls of one Steward. A weight scales how strongly the kingdom's
/// reserve comparison favours that resource (lowest reserve per weight first);
/// a weight of zero makes it a last resort. The cap bounds managed villagers,
/// and training stays off until the owner turns it on.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StewardSettings {
    pub weights: [u8; 4],
    pub cap: u8,
    pub training: bool,
}

impl Default for StewardSettings {
    fn default() -> Self {
        Self {
            weights: DEFAULT_MIX,
            cap: STEWARD_RULES.max_villagers as u8,
            training: false,
        }
    }
}

impl StewardSettings {
    /// Every weight and the cap lie within 0..=100, and some weight is positive.
    pub fn is_valid(&self) -> bool {
        self.cap <= 100
            && self.weights.iter().all(|w| *w <= 100)
            && self.weights.iter().any(|w| *w > 0)
    }
}

/// Inclusive spans of the `steward_economy` phase, timed in a replay and a
/// headless game and never on a live server: first each kind of office, then
/// the parts of a Steward or Vassal pass.
pub const STEWARD_SPANS: [&str; 51] = [
    "generals_look",
    "office_safety",
    "vassals",
    "send_builders",
    "generals_act",
    "stewards",
    "other_offices",
    "steward_hires",
    "steward_prepare",
    "steward_apply_view",
    "steward_gather_check",
    "steward_strays",
    "steward_stray_search",
    "steward_due",
    "steward_queues",
    "steward_publish",
    "steward_gather_start",
    "steward_walk",
    "steward_members",
    "steward_transfers",
    "steward_regions",
    "steward_release",
    "steward_snapshot",
    "steward_send_away",
    "steward_adopt",
    "steward_watchdog",
    "steward_discover",
    "steward_navy",
    "steward_support",
    "steward_rebalance",
    "steward_idle",
    "steward_grove",
    "steward_job",
    "steward_census",
    "steward_j_reclaim_farm",
    "steward_j_food",
    "steward_j_help_foundation",
    "steward_j_build_local",
    "steward_j_resource",
    "steward_j_camp_resource",
    "steward_members_copy",
    "steward_building_sweep",
    "steward_building_copy",
    "steward_farms",
    "steward_wood",
    "steward_retire",
    "steward_relocate",
    "vassal_walk",
    "vassal_members",
    "vassal_plans",
    "vassal_castellans",
];

impl crate::GameWorld {
    pub(in crate::game_world::economy) fn steward_span(
        &self,
        name: &'static str,
    ) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        self.planning_probe
            .as_ref()
            .and_then(|probe| probe.movement_span(name))
    }
}
