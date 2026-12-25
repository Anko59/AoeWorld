//! A headless match put back from the bytes of a snapshot (the game score's counted plays): the
//! world is restored as a save restores it, and the AIs start again from what their players own.
use super::{HeadlessError, HeadlessMatch, HeadlessPlan, open};
use crate::GameplayService;
use crate::gameplay::SlotSetup;
use aoe_simulation::WorldSnapshot;
use std::collections::BTreeMap;

impl HeadlessMatch {
    /// The world now, as the bytes `from_snapshot` reads.
    pub async fn snapshot_bytes(&self) -> Result<Vec<u8>, HeadlessError> {
        let snapshot = self.snapshot().await?;
        postcard::to_allocvec(&snapshot).map_err(|error| HeadlessError(error.to_string()))
    }

    /// The world now.
    pub async fn snapshot(&self) -> Result<WorldSnapshot, HeadlessError> {
        let hash = self
            .gameplay
            .map_hash()
            .ok_or_else(|| HeadlessError("this match has no map to snapshot".to_owned()))?;
        self.gameplay
            .inspect_scale_world(|world| world.snapshot(hash))
            .await
            .ok_or_else(|| HeadlessError("this world cannot be snapshotted".to_owned()))
    }

    /// The match of a snapshot's `bytes` on the plan's map. Each player that owns a unit gets a
    /// seat, the first a person when the plan asks for one.
    pub async fn from_snapshot(plan: &HeadlessPlan, bytes: &[u8]) -> Result<Self, HeadlessError> {
        let snapshot: WorldSnapshot =
            postcard::from_bytes(bytes).map_err(|error| HeadlessError(error.to_string()))?;
        let (state, package) = open(&plan.package_directory, &plan.map_hash).await?;
        let mut world = Self::bare_world(&plan.package_directory, &plan.map_hash).await?;
        world
            .restore_snapshot_with_probe(
                std::borrow::Cow::Owned(snapshot),
                package.content_hash,
                &|| false,
                &mut |_| {},
            )
            .map_err(|error| HeadlessError(format!("the snapshot cannot be restored: {error}")))?;
        let mut primary = BTreeMap::new();
        for unit in world.units() {
            let id = primary.entry(unit.player).or_insert(unit.id);
            *id = (*id).min(unit.id);
        }
        let setups: Vec<SlotSetup> = primary
            .into_iter()
            .enumerate()
            .map(|(slot, (player, primary_unit_id))| SlotSetup {
                player,
                primary_unit_id,
                human: plan.human && slot == 0,
            })
            .collect();
        if setups.is_empty() {
            return Err(HeadlessError(
                "the snapshot leaves no player a unit".to_owned(),
            ));
        }
        let service =
            GameplayService::from_world_slots(world, setups, Some(package.content_hash), None);
        Ok(Self::with_gameplay(&state, service, plan, None, false).await)
    }
}
