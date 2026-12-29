//! AI stage lists preserve fishing grounds, but no embarked cargo. Put two transports
//! beside a fishing boat and send them against a defended shore in both runs.
use super::super::BoxError;
use super::super::moments::{AROUND, Cast, Found, Game};
use super::{Landing, SAIL, far};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_simulation::{BuildingKind, ConstructionState, GameWorld, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

impl Game {
    pub fn expeditions(&self) -> Vec<Found> {
        let soldiers = self.soldiers();
        let files: BTreeMap<_, _> = self.world.units.iter().map(|r| (r.unit.id, r)).collect();
        let realms: BTreeSet<_> = self
            .world
            .units
            .iter()
            .filter(|r| r.unit.hp > 0)
            .map(|r| r.unit.player)
            .chain(
                self.world
                    .buildings
                    .iter()
                    .filter(|b| b.hp > 0)
                    .map(|b| b.player),
            )
            .filter(|player| !self.people.contains(player))
            .collect();
        let mut found = Vec::new();
        let boats = self.outdoors(|k| k == UnitKind::FishingShip);
        for b in &self.world.buildings {
            if b.state != ConstructionState::Complete
                || !matches!(
                    b.kind,
                    BuildingKind::TownCenter
                        | BuildingKind::Castle
                        | BuildingKind::Barracks
                        | BuildingKind::Mill
                )
            {
                continue;
            }
            let goal = b.footprint.min;
            let Some(boat) = boats
                .iter()
                .filter(|boat| (10..=SAIL - 2).contains(&far(boat.tile, goal)))
                .min_by_key(|boat| (far(boat.tile, goal), boat.id))
            else {
                continue;
            };
            let Some(&enemy) = realms
                .iter()
                .find(|&&player| self.world.at_war(b.player, player))
            else {
                continue;
            };
            let place =
                TileRect::from_xywh(goal.x - AROUND, goal.y - AROUND, 2 * AROUND, 2 * AROUND);
            let defenders: Vec<_> = soldiers
                .iter()
                .filter(|m| m.player == b.player && place.contains(m.tile))
                .flat_map(|m| files[&m.id].file_ids())
                .collect();
            if defenders.len() >= 5 {
                found.push(Found {
                    place,
                    off: defenders.len().abs_diff(24) as f64,
                    cast: Cast::Expedition(b.player, enemy, goal, boat.id, defenders),
                });
            }
        }
        found
    }
}

pub(in super::super) fn launch(
    world: &mut GameWorld,
    realm: PlayerId,
    enemy: PlayerId,
    goal: TileCoord,
    boat: EntityId,
    defend: &[EntityId],
) -> Result<Landing, BoxError> {
    let anchor = world.unit(boat).ok_or("missing fishing boat")?.position;
    let mut ships = Vec::new();
    let mut party = Vec::new();
    let roster = [UnitKind::ManAtArms, UnitKind::Archer, UnitKind::Knight].repeat(4);
    for _ in 0..2 {
        let ship = world
            .spawn_kind(enemy, UnitKind::TransportShip, anchor)
            .map_err(|why| format!("transport: {why:?}"))?;
        let cargo = world
            .stage_landing_party(ship, &roster)
            .map_err(|why| format!("cargo: {why:?}"))?;
        party.extend(cargo);
        ships.push(ship);
    }
    Ok(Landing::new(
        world,
        realm,
        goal,
        &ships,
        &[party, defend.to_vec()],
    ))
}
