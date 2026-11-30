//! A headless match laid from a stage list (#1109, step 5): the nightly benchmark game resumes
//! from one between its chained jobs, and pull requests play from its stages. The list's players,
//! finished buildings and units go onto the bare map; each player that still has a unit gets a
//! seat, the first a person when the plan asks for one. The AIs start again from what they own.
use super::{HeadlessError, HeadlessMatch, HeadlessPlan, human, open};
use crate::gameplay::SlotSetup;
use crate::gameplay_match::install;
use crate::{AiRuntime, GameplayService};
use aoe_simulation::{StageApplied, StageList};

impl HeadlessMatch {
    /// The match of `list` on the plan's map, and what of the list found room. The plan's seats
    /// and late-game scale are not used: the list says who plays and what they own.
    pub async fn from_stage(
        plan: &HeadlessPlan,
        list: &StageList,
    ) -> Result<(Self, StageApplied), HeadlessError> {
        let (state, package) = open(&plan.package_directory, &plan.map_hash).await?;
        let mut world = Self::bare_world(&plan.package_directory, &plan.map_hash).await?;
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
        service.ai_seats.record_orders(plan.record_orders);
        let gameplay = service.clone();
        install(&state, service, AiRuntime::Rust).await;
        let human = if plan.human {
            Some(tokio::sync::Mutex::new(human::Human::join(&gameplay).await))
        } else {
            None
        };
        Ok((
            Self {
                _state: state,
                gameplay,
                human,
            },
            applied,
        ))
    }
}
