use crate::SlotInfo;
use crate::gameplay_match::result;
use aoe_ai::levels::{Entry, TODAY, TODAY_NAME};
use aoe_core::{FIXED_SUBUNITS_PER_TILE, PlayerId, WorldPosition};
use aoe_simulation::{BuildingKind, GameUnit, GameWorld, UnitKind, UnitTask};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

fn occupants(
    building: &aoe_simulation::GameBuilding,
) -> impl Iterator<Item = (aoe_simulation::GameUnit, WorldPosition)> + '_ {
    let at = WorldPosition::new(
        (building.footprint.min.x + building.footprint.max.x) * FIXED_SUBUNITS_PER_TILE / 2,
        (building.footprint.min.y + building.footprint.max.y) * FIXED_SUBUNITS_PER_TILE / 2,
    );
    building.garrison.iter().map(move |g| (g.unit, at))
}

/// Arrays this long have no `Default`, so the zero value is explicit.
struct Counts<const N: usize>([usize; N]);
impl<const N: usize> Default for Counts<N> {
    fn default() -> Self {
        Self([0; N])
    }
}

#[derive(Default, Serialize)]
struct Player {
    id: u16,
    kind: &'static str,
    status: &'static str,
    crown: Option<aoe_core::CrownState>,
    age: String,
    population: usize,
    units: BTreeMap<String, usize>,
    /// What the seat's civilisation calls its own units among them.
    unit_names: BTreeMap<String, String>,
    buildings: BTreeMap<String, usize>,
    resources: Value,
    town_centers: Vec<Value>,
    completed_town_centers: usize,
    completed_castles: usize,
    idle_villagers: usize,
    army: Value,
    /// Closeness to victory of a seat (`result`); none for a player without a seat.
    closeness: Option<f64>,
    activity: &'static str,
    kills: u64,
    losses: u64,
    /// What the seat wasted and spent, with the same figures per game minute.
    waste: Value,
    #[serde(skip)]
    activities: [usize; 5],
    #[serde(skip)]
    army_sum: (i64, i64, usize),
    #[serde(skip)]
    marching_soldiers: usize,
    #[serde(skip)]
    unit_counts: Counts<{ UnitKind::COUNT }>,
    #[serde(skip)]
    building_counts: Counts<{ BuildingKind::CODES.len() }>,
}

fn position(at: WorldPosition) -> Value {
    json!({"x": f64::from(at.x) / f64::from(FIXED_SUBUNITS_PER_TILE),
           "y": f64::from(at.y) / f64::from(FIXED_SUBUNITS_PER_TILE)})
}
fn center(rect: aoe_core::TileRect) -> Value {
    json!({"x": (f64::from(rect.min.x) + f64::from(rect.max.x)) / 2.0,
           "y": (f64::from(rect.min.y) + f64::from(rect.max.y)) / 2.0})
}

fn unit_activity(unit: &GameUnit) -> usize {
    match unit.task {
        UnitTask::Attacking => 3,
        UnitTask::Building | UnitTask::Seeding => 1,
        UnitTask::Gathering
        | UnitTask::Returning
        | UnitTask::Carrying
        | UnitTask::Farming
        | UnitTask::Hunting
        | UnitTask::Fishing
        | UnitTask::Shepherding => 0,
        _ if unit.moving || unit.planning => 4,
        _ => 2,
    }
}

/// A seat's waste counters, the route work it asked for and the value its
/// fights cost it, each also per game minute of the match so far.
fn waste(world: &GameWorld, player: PlayerId, minutes: f64) -> Value {
    let [reversals, idle, stuck] = world.march_waste(player);
    let load = world.owner_load(player);
    let rate = |count: u64| {
        if minutes > 0.0 {
            count as f64 / minutes
        } else {
            0.0
        }
    };
    json!({
        "minutes": minutes,
        "march_reversals": reversals,
        "army_idle_minutes": idle,
        "stuck_unit_minutes": stuck,
        "route_searches": load.route_searches,
        "route_work": load.route_work,
        "armies_spent": load.value_lost,
        "value_destroyed": load.value_destroyed,
        "per_minute": {
            "march_reversals": rate(reversals),
            "army_idle_minutes": rate(idle),
            "stuck_unit_minutes": rate(stuck),
            "route_searches": rate(load.route_searches),
            "route_work": rate(load.route_work),
            "armies_spent": rate(load.value_lost),
        },
    })
}

fn conquest(event: &aoe_core::ConquestEvent) -> Value {
    use aoe_core::ConquestKind::*;
    let kind = match event.kind {
        SeatCaptured => "seat",
        ManagerKilled => "manager",
        KingKilled => "king",
        KingdomTaken => "kingdom",
    };
    json!({ "tick": event.tick, "kind": kind, "id": event.loser.0, "by": event.winner.0,
        "entity": event.entity.0, "attacker": event.attacker, "x": event.at.x, "y": event.at.y })
}

pub(super) fn match_state(world: &GameWorld, seats: &[SlotInfo], tick_hz: u32) -> Value {
    // The waste, route and fight figures restart on load; rate them over the
    // minutes since they began, not the whole restored game clock.
    let observed = world
        .tick()
        .0
        .saturating_sub(world.waste_observed_since().0);
    let observed_minutes = observed as f64 / (60.0 * f64::from(tick_hz.max(1)));
    let mut players = BTreeMap::<PlayerId, Player>::new();
    for seat in seats {
        players.insert(
            seat.player,
            Player {
                id: seat.player.0,
                kind: if seat.human { "human" } else { "ai" },
                ..Player::default()
            },
        );
    }
    for economy in world.players() {
        let player = players.entry(economy.player).or_insert_with(|| Player {
            id: economy.player.0,
            kind: "ai",
            ..Player::default()
        });
        player.age = format!("{:?}", economy.age);
        let resources = economy.stockpile;
        player.resources = json!({"food": resources.food, "wood": resources.wood,
                                  "gold": resources.gold, "stone": resources.stone});
    }
    // Shelter occupants retain population and identity outside map storage.
    let sheltered = world
        .buildings()
        .flat_map(|b| occupants(&b).collect::<Vec<_>>());
    for (unit, at, sheltered) in world
        .units()
        .map(|u| (u, u.position, false))
        .chain(sheltered.map(|(u, at)| (u, at, true)))
        .filter(|(u, _, _)| u.hp > 0 && !world.is_deserter(u.id))
    {
        let player = players.entry(unit.player).or_insert_with(|| Player {
            id: unit.player.0,
            kind: "ai",
            ..Player::default()
        });
        let size = if sheltered {
            1
        } else {
            world.file_size(unit.id)
        };
        if unit.kind != UnitKind::King {
            player.population += size;
        }
        if let Some(count) = player.unit_counts.0.get_mut(unit.kind as usize) {
            *count += size;
        }
        if !sheltered
            && unit.kind == UnitKind::Villager
            && matches!(unit.task, UnitTask::Idle | UnitTask::Carrying)
            && !unit.moving
            && !unit.planning
        {
            player.idle_villagers += 1;
        }
        if !sheltered
            && world
                .unit_class(unit.player, unit.kind)
                .soldier_role()
                .is_some()
            && (unit.moving || unit.planning)
            && unit.task != UnitTask::Attacking
        {
            player.marching_soldiers += size;
        }
        player.activities[unit_activity(&unit)] += size;
        if world.army_class(unit.player, unit.kind).is_some() {
            player.army_sum.0 += i64::from(at.x) * size as i64;
            player.army_sum.1 += i64::from(at.y) * size as i64;
            player.army_sum.2 += size;
        }
    }
    for building in world.buildings().filter(|b| b.hp > 0) {
        let player = players.entry(building.player).or_insert_with(|| Player {
            id: building.player.0,
            kind: "ai",
            ..Player::default()
        });
        if let Some(count) = player.building_counts.0.get_mut(building.kind as usize) {
            *count += 1;
        }
        if building.kind == BuildingKind::TownCenter {
            player.town_centers.push(center(building.footprint));
            player.completed_town_centers += usize::from(building.is_complete());
        } else if building.kind == BuildingKind::Castle && building.is_complete() {
            player.completed_castles += 1;
        }
    }
    for (id, player) in &mut players {
        let catalogue = aoe_simulation::civilisation::Catalogue(world.civilisation_rules(*id));
        // Format each occupied kind once per player, rather than allocating
        // a temporary String for every entity while holding the world lock.
        for kind in UnitKind::CODES {
            let count = player.unit_counts.0[kind as usize];
            if count > 0 {
                player.units.insert(kind.actor_key(), count);
                if let Some(own) = catalogue.unit(kind)
                    && aoe_simulation::civilisation::Catalogue(None)
                        .unit(kind)
                        .is_none_or(|base| base.name != own.name)
                {
                    player
                        .unit_names
                        .insert(kind.actor_key(), own.name.to_owned());
                }
            }
        }
        for kind in BuildingKind::CODES {
            let count = player.building_counts.0[kind as usize];
            if count > 0 {
                player.buildings.insert(kind.actor_key(), count);
            }
        }
        player.crown = world.crown_state(*id);
        player.status = if world.defeated(*id)
            || (player.crown.is_none() && player.population == 0 && player.buildings.is_empty())
        {
            "eliminated"
        } else {
            "alive"
        };
        if player.age.is_empty() {
            player.age = "Dark".into();
        }
        if player.resources.is_null() {
            player.resources = json!({"food":0,"wood":0,"gold":0,"stone":0});
        }
        // Ties follow this documented order; a player without units is idle.
        let names = ["gathering", "building", "idle", "attacking", "marching"];
        let dominant = player
            .activities
            .iter()
            .enumerate()
            .max_by_key(|(i, count)| (**count, std::cmp::Reverse(*i)));
        player.activity = dominant
            .filter(|(_, count)| **count > 0)
            .map_or("idle", |(i, _)| names[i]);
        let (x, y, size) = player.army_sum;
        let centroid = (size > 0).then(|| {
            json!({
                "x": x as f64 / size as f64 / f64::from(FIXED_SUBUNITS_PER_TILE),
                "y": y as f64 / size as f64 / f64::from(FIXED_SUBUNITS_PER_TILE)
            })
        });
        player.army = json!({"size":size,"centroid":centroid,"marching":player.marching_soldiers});
        (player.kills, player.losses) = world.player_combat_totals(*id);
        player.waste = waste(world, *id, observed_minutes);
    }
    // The closeness score and the decision (`result`) of the live match, the same as the record's.
    let ids: Vec<PlayerId> = seats.iter().map(|seat| seat.player).collect();
    let evaluation = result::evaluate(world, &ids, tick_hz);
    for (seat, closeness) in evaluation.seats.iter().zip(&evaluation.closeness) {
        if let Some(player) = players.get_mut(&seat.player) {
            player.closeness = Some(*closeness);
        }
    }
    let decided = evaluation.decided.as_ref().map(|(condition, winners)| {
        json!({"condition": condition,
               "winners": winners.iter().map(|p| p.0).collect::<Vec<_>>()})
    });
    let counts = world.combat_telemetry();
    json!({"tick":world.tick().0,"fog_disabled":world.fog_disabled(),
           "players":players.into_values().collect::<Vec<_>>(),
           "conquests":world.conquest_events().iter().map(conquest).collect::<Vec<_>>(),
           "conquest_tick_hz":aoe_core::REFERENCE_HZ,
           "result":decided,
           "combat_per_minute":{"melee_hits":counts.melee_hits,"ranged_hits":counts.ranged_hits,"deaths":counts.deaths}})
}

/// Adds to each AI seat of a summary which AI plays it: the level it was given
/// (null without one), the AI's id and its name.
pub(super) fn name_ai(report: &mut Value, seats: &[(PlayerId, Option<&Entry>)]) {
    let Some(players) = report["players"].as_array_mut() else {
        return;
    };
    for player in players {
        let id = player["id"].as_u64();
        let seat = seats.iter().find(|(seat, _)| id == Some(u64::from(seat.0)));
        let Some((_, entry)) = seat else {
            continue;
        };
        player["level"] = json!(entry.map(|entry| entry.level.name()));
        player["ai"] = json!(entry.map_or(TODAY, |entry| entry.id));
        player["ai_name"] = json!(entry.map_or(TODAY_NAME, |entry| entry.name));
    }
}

pub(super) fn player_state(
    world: &GameWorld,
    player: PlayerId,
    offset: usize,
    limit: usize,
) -> Value {
    // Stream across authoritative storage, only allocating the requested page.
    // Ordering is units in storage order then buildings in id order; tick is
    // included so callers can detect changes between pages of a live match.
    let units = world
        .field_units()
        .filter(|u| u.player == player && u.hp > 0);
    let buildings = world.buildings().filter(|b| b.player == player && b.hp > 0);
    let mut total = 0;
    let mut entities = Vec::with_capacity(limit);
    for unit in units {
        if total >= offset && entities.len() < limit {
            entities.push(
                json!({"id":unit.id.0,"category":"unit","kind":unit.kind.actor_key(),
                "position":position(unit.position),"task":format!("{:?}",unit.task)}),
            );
        }
        total += 1;
    }
    for building in buildings {
        if total >= offset && entities.len() < limit {
            entities.push(
                json!({"id":building.id.0,"category":"building","kind":building.kind.actor_key(),
                "position":center(building.footprint),"task":format!("{:?}",building.state)}),
            );
        }
        total += 1;
    }
    let next = offset.saturating_add(entities.len());
    json!({"id":player.0,"tick":world.tick().0,"offset":offset,"limit":limit,"total":total,
           "next_offset":(next < total).then_some(next),"entities":entities})
}
