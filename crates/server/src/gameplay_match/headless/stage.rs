//! A headless match laid from a stage list (#1109, step 5): the nightly benchmark game resumes
//! from one between its chained jobs, and pull requests play from its stages. The list's players,
//! finished buildings and units go onto the bare map; each player that still has a unit gets a
//! seat, the first a person when the plan asks for one. The AIs start again from what they own.
//!
//! The plan's seed is the order the units are laid in (#1109 step 11). A stage game uses no other
//! randomness, so without it every seed played the same game and a row had no spread. Another
//! order gives the units other ids, so the world visits them in another order: the same state,
//! another game, which shows how far a row moves by chance.
use super::{HeadlessError, HeadlessMatch, HeadlessPlan, open};
use crate::GameplayService;
use crate::gameplay::SlotSetup;
use aoe_simulation::{StageApplied, StageList};

impl HeadlessMatch {
    /// The match of `list` on the plan's map, and what of the list found room. The plan's seats
    /// and late-game scale are not used: the list says who plays and what they own. Its units are
    /// laid in the order of the plan's seed.
    pub async fn from_stage(
        plan: &HeadlessPlan,
        list: &StageList,
    ) -> Result<(Self, StageApplied), HeadlessError> {
        let (state, package) = open(&plan.package_directory, &plan.map_hash).await?;
        let mut world = Self::bare_world(&plan.package_directory, &plan.map_hash).await?;
        let list = &in_seed_order(list, plan.seed);
        let applied = world.apply_stage_list(list);
        let setups: Vec<SlotSetup> = list
            .players
            .iter()
            .filter_map(|player| {
                world
                    .units()
                    .filter(|unit| unit.player == player.player)
                    .map(|unit| unit.id)
                    .min()
                    .map(|primary_unit_id| (player.player, primary_unit_id))
            })
            .enumerate()
            .map(|(slot, (player, primary_unit_id))| SlotSetup {
                player,
                primary_unit_id,
                human: plan.human && slot == 0,
            })
            .collect();
        if setups.is_empty() {
            return Err(HeadlessError(
                "the stage list leaves no player a unit".to_owned(),
            ));
        }
        let service =
            GameplayService::from_world_slots(world, setups, Some(package.content_hash), None);
        Ok((
            Self::with_gameplay(&state, service, plan, None, false).await,
            applied,
        ))
    }
}

/// `list` with its units in the order `seed` gives: SplitMix64 drives a Fisher-Yates shuffle, so
/// a seed is always the same order.
pub(crate) fn in_seed_order(list: &StageList, seed: u64) -> StageList {
    let mut state = seed;
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let mut ordered = list.clone();
    for i in (1..ordered.units.len()).rev() {
        let j = (next() % (i as u64 + 1)) as usize;
        ordered.units.swap(i, j);
    }
    ordered
}
