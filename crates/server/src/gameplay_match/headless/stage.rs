//! A headless match laid from a stage list (#1109, step 5): the nightly benchmark game resumes
//! from one between its chained jobs, and pull requests play from its stages. The list's players,
//! finished buildings and units go onto the bare map; each player that still has a unit gets a
//! seat, one of them a person when the plan asks for one (`seat_person`). The AIs start again
//! from what they own.
//!
//! The plan's seed is the order the units are laid in (#1109 step 11). A stage game uses no other
//! randomness, so without it every seed played the same game and a row had no spread. Another
//! order gives the units other ids, so the world visits them in another order: the same state,
//! another game, which shows how far a row moves by chance.
use super::{HeadlessError, HeadlessMatch, HeadlessPlan};
use crate::GameplayService;
use crate::gameplay::SlotSetup;
use crate::gameplay_match::MatchError;
use crate::gameplay_match::places::Places;
use aoe_core::PlayerId;
use aoe_simulation::{GameWorld, StageApplied, StageList};

impl HeadlessMatch {
    /// The match of `list` on the plan's map, and what of the list found room. The plan's seats
    /// and late-game scale are not used: the list says who plays and what they own. Its units are
    /// laid in the order of the plan's seed.
    pub async fn from_stage(
        plan: &HeadlessPlan,
        list: &StageList,
    ) -> Result<(Self, StageApplied), HeadlessError> {
        Self::from_stage_with_candidates(plan, list, None).await
    }

    /// `from_stage` with one config per AI seat in slot order (`seat_players` names them): how
    /// `ai-games` plays candidates on half the seats of a stage.
    pub async fn from_stage_with_candidates(
        plan: &HeadlessPlan,
        list: &StageList,
        candidates: Option<&[aoe_ai::Config]>,
    ) -> Result<(Self, StageApplied), HeadlessError> {
        Self::from_stage_region(plan, list, None, candidates).await
    }

    /// Restore a stage on the original map or the public arena it was played on.
    pub async fn from_stage_region(
        plan: &HeadlessPlan,
        list: &StageList,
        cut: Option<aoe_core::TileRect>,
        candidates: Option<&[aoe_ai::Config]>,
    ) -> Result<(Self, StageApplied), HeadlessError> {
        let (state, package, mut world) =
            Self::stage_ground(&plan.package_directory, &plan.map_hash, cut).await?;
        if cut.is_some() {
            world.set_limits(
                crate::gameplay_match::MatchRules::default().limits(Self::seat_players(list).len()),
            );
        }
        crate::civilisations::install(
            &mut world,
            list.civilisations.as_ref(),
            plan.civilisations.as_ref(),
        )
        .map_err(HeadlessError)?;
        crate::civilisations::playable(&world, list).map_err(HeadlessError)?;
        let list = &in_seed_order(list, plan.seed);
        let applied = world.apply_stage_list(list);
        if applied.resources_skipped > 0 {
            return Err(HeadlessError(format!(
                "the stage list's {} used trees and mines do not fit this map",
                applied.resources_skipped
            )));
        }
        let mut setups = player_setups(&world, list);
        if setups.is_empty() {
            return Err(HeadlessError(
                "the stage list leaves no player a unit".to_owned(),
            ));
        }
        if plan.human {
            seat_person(&world, &mut setups);
        }
        if let Some(configs) = candidates {
            if configs.len() != setups.len() - usize::from(plan.human) {
                return Err(HeadlessError("expected one candidate per AI seat".into()));
            }
            for config in configs {
                config.validate_against_default().map_err(HeadlessError)?;
            }
        }
        let place = Places::new(&package, cut, plan.seed, &state.geodata_cache_directory);
        let names = place.names(&world, &setups);
        let service = GameplayService::from_named_world_slots(
            world,
            setups,
            Some(package.content_hash),
            None,
            names,
        );
        Ok((
            Self::with_gameplay(&state, service, plan, candidates, false).await,
            applied,
        ))
    }

    /// The players of `list` that own a unit, in the slot order the match seats them: the
    /// length and order of the candidates the stage starts expect.
    pub fn seat_players(list: &StageList) -> Vec<PlayerId> {
        list.players
            .iter()
            .map(|player| player.player)
            .filter(|player| list.units.iter().any(|unit| unit.player == *player))
            .collect()
    }
}

/// Makes one seat the scripted person's. The person keeps a seat that is no computer player's
/// (a snapshot remembers which). On a freshly laid list that is player 0, the person of the
/// nightly game, or once that realm is gone the smallest realm: a large computer realm under a
/// person's Stewards, who manage 100 villagers each, would stand mostly idle.
pub(super) fn seat_person(world: &GameWorld, setups: &mut [SlotSetup]) {
    if let Some(person) = setups.iter_mut().min_by_key(|setup| {
        let units = world.units().filter(|u| u.player == setup.player).count();
        let computer = world.diplomacy_ai_seat(setup.player);
        (computer, setup.player != PlayerId(0), units)
    }) {
        person.human = true;
    }
}

/// One computer seat per player of `list` that owns a unit in `world`.
fn player_setups(world: &GameWorld, list: &StageList) -> Vec<SlotSetup> {
    list.players
        .iter()
        .filter_map(|player| {
            world
                .units()
                .filter(|unit| unit.player == player.player)
                .map(|unit| unit.id)
                .min()
                .map(|primary_unit_id| (player.player, primary_unit_id))
        })
        .map(|(player, primary_unit_id)| SlotSetup {
            player,
            primary_unit_id,
            human: false,
        })
        .collect()
}

/// A stage laid on the world of a cut match (`rules.stage` of `from_match_rules_stored`). The
/// seats are the players of the list that own a unit, in list order; `humans` says which are
/// persons. Returns the service and the units placed.
pub(in crate::gameplay_match) fn lay_on_world(
    mut world: GameWorld,
    list: &StageList,
    seed: u64,
    humans: &[bool],
    hash: [u8; 32],
    place: &Places<'_>,
    catalogue: Option<&crate::civilisations::Civilisations>,
) -> Result<(GameplayService, u64), MatchError> {
    crate::civilisations::install(&mut world, list.civilisations.as_ref(), catalogue)
        .map_err(MatchError::Civilisations)?;
    crate::civilisations::playable(&world, list).map_err(MatchError::Civilisations)?;
    let list = in_seed_order(list, seed);
    let applied = world.apply_stage_list(&list);
    let mut setups = player_setups(&world, &list);
    if setups.len() != humans.len() {
        return Err(MatchError::Stage(format!(
            "{} players own a unit after laying the stage, {} seats asked",
            setups.len(),
            humans.len()
        )));
    }
    for (setup, human) in setups.iter_mut().zip(humans) {
        setup.human = *human;
    }
    let names = place.names(&world, &setups);
    let service = GameplayService::from_named_world_slots(world, setups, Some(hash), None, names);
    Ok((service, applied.units_placed as u64))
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
