//! A bounded deterministic plan, executed through ordinary rally/train orders.
use super::*;
mod batch;
use aoe_core::{FIXED_SUBUNITS_PER_TILE, ScreenPoint, WorldPosition};
use aoe_protocol::{GameplayClientMessage as Message, RallyTarget};
pub(crate) use batch::Batch;
use wasm_bindgen::prelude::wasm_bindgen;

#[derive(Clone, Copy)]
pub(super) struct HereRequest {
    pub kind: UnitKind,
    pub count: usize,
    pub position: WorldPosition,
}

fn distance(b: &GameplayBuildingState, p: WorldPosition) -> u64 {
    let dx = ((i64::from(b.footprint.min.x) + i64::from(b.footprint.max.x))
        * (i64::from(FIXED_SUBUNITS_PER_TILE) / 2)
        - i64::from(p.x))
    .unsigned_abs();
    let dy = ((i64::from(b.footprint.min.y) + i64::from(b.footprint.max.y))
        * (i64::from(FIXED_SUBUNITS_PER_TILE) / 2)
        - i64::from(p.y))
    .unsigned_abs();
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))
}

pub(super) fn plan(
    buildings: &[GameplayBuildingState],
    player: Option<&GameplayPlayerState>,
    owner: PlayerId,
    request: HereRequest,
    pending: &PendingTraining,
    occupied: impl Fn(&GameplayBuildingState) -> bool,
) -> Vec<EntityId> {
    let Some(player) = player else {
        return Vec::new();
    };
    let Some(cost) = availability::training_cost(request.kind, player.researched) else {
        return Vec::new();
    };
    let mut stockpile = pending.unspent(player.stockpile);
    let mut population = player.population_used;
    for entry in &pending.entries {
        if entry.2.is_none_or(|tick| tick > pending.observed) {
            population = population.saturating_add(1);
        }
    }
    let queued: usize = buildings
        .iter()
        .filter(|b| b.player == owner && b.hp > 0)
        .map(|b| b.queued_units().count())
        .sum();
    population = population.saturating_add(queued as u32);
    let mut rally_count = 0;
    let mut result = Vec::new();
    for _ in 0..request.count.min(10) {
        if population >= player.population_cap
            || !matches!(availability::cost(stockpile, cost), Availability::Ready)
        {
            break;
        }
        let queued = |b: &GameplayBuildingState| {
            b.production_queue.len()
                + pending.count(b.id)
                + result.iter().filter(|id| **id == b.id).count()
        };
        let next = buildings
            .iter()
            .filter(|b| {
                b.hp > 0
                    && queued(b) < aoe_protocol::MAX_PRODUCTION_QUEUE
                    && (request.kind != UnitKind::Steward
                        || (!occupied(b) && pending.count(b.id) == 0 && !result.contains(&b.id)))
                    && matches!(
                        availability::training(b, Some(player), owner, request.kind),
                        Availability::Ready
                    )
            })
            .min_by_key(|b| (distance(b, request.position), queued(b), b.id));
        let Some(building) = next else {
            break;
        };
        let new_rally = !result.contains(&building.id);
        let messages =
            pending.entries.len() + result.len() + rally_count + 1 + usize::from(new_rally);
        if messages
            > aoe_protocol::HUMAN_COMMAND_BURST
                .min(aoe_protocol::MAX_PENDING_COMMANDS_PER_CONNECTION)
        {
            break;
        }
        rally_count += usize::from(new_rally);
        result.push(building.id);
        subtract(&mut stockpile, cost);
        population = population.saturating_add(1);
    }
    result
}

#[wasm_bindgen(inline_js = "
export function here_take(values) { const v = window.aoeNavigation?.production?.take(); if (v) values.set(v); }
export function here_placed(ok) { window.aoeNavigation?.production?.placed(ok); }
export function here_result(count) { window.aoeNavigation?.production?.result(count); }
export function here_progress(count, done) { window.aoeNavigation?.production?.accepted(count, done); }
")]
extern "C" {
    fn here_take(values: &mut [f64]);
    fn here_placed(ok: bool);
    fn here_result(count: usize);
    fn here_progress(count: usize, done: bool);
}

pub(in super::super::super) fn click(client: &mut Client, point: ScreenPoint) -> bool {
    if !crate::playground::game::strategic::active(client) {
        return false;
    }
    let mut values = [f64::NAN; 2];
    here_take(&mut values);
    if !values.iter().all(|v| v.is_finite()) {
        return false;
    }
    let world = crate::playground::game::strategic::world_at_screen(client, point);
    if !world.iter().all(|value| value.is_finite())
        || world[0] < 0.0
        || world[1] < 0.0
        || world[0] >= f64::from(client.config.width_tiles)
        || world[1] >= f64::from(client.config.height_tiles)
    {
        here_placed(false);
        return true;
    }
    let Ok(position) = WorldPosition::from_i64(
        (world[0] * f64::from(FIXED_SUBUNITS_PER_TILE)).round() as i64,
        (world[1] * f64::from(FIXED_SUBUNITS_PER_TILE)).round() as i64,
    ) else {
        return true;
    };
    client.village.here_destination = Some(client.config.snap_ground_position(position));
    here_placed(true);
    true
}

/// Trains `count` of `unit` at the nearest eligible producers and rallies them
/// to the stored destination.
pub(in super::super::super) fn order(client: &mut Client, unit: usize, count: u32) {
    let Some(kind) = UnitKind::ALL.get(unit).copied() else {
        return;
    };
    let Some(position) = client.village.here_destination else {
        here_result(0);
        return;
    };
    if client.village.here_orders.active() {
        here_result(0);
        return;
    }
    let request = HereRequest {
        kind,
        count: (count as usize).clamp(1, 10),
        position,
    };
    let player = owner(client);
    let orders = plan(
        &client.village.buildings,
        client.village.players.iter().find(|p| p.player == player),
        player,
        request,
        &client.village.pending_training,
        |b| {
            super::has_steward(b)
                || client.units.values().any(|u| {
                    u.hp > 0
                        && u.player == player
                        && u.kind == UnitKind::Steward
                        && u.home_castle == Some(b.id)
                })
        },
    );
    let count = orders.len();
    let mut batch = Batch::new(kind);
    for (at, &id) in orders.iter().enumerate() {
        if !orders[..at].contains(&id) {
            let sequence = client.next_sequence;
            batch.rallies.push((
                sequence,
                id,
                orders.iter().filter(|other| **other == id).count(),
            ));
            super::super::orders::send(
                client,
                Message::SetRallyOrder {
                    sequence,
                    building_id: id,
                    target: RallyTarget::Ground(position),
                },
            );
        }
    }
    client.village.here_orders = batch;
    here_result(count);
}

pub(in super::super::super) fn acknowledge(
    client: &mut Client,
    sequence: u64,
    result: CommandResult,
) {
    if !client.village.here_orders.active() {
        return;
    }
    let mut batch = std::mem::take(&mut client.village.here_orders);
    if let Some(ack) = batch.acknowledge(sequence, result) {
        if let batch::Ack::Rally(id, count) = ack
            && let Some(kind) = batch.kind
            && let Some(player) = client
                .village
                .players
                .iter()
                .find(|p| p.player == owner(client))
            && let Some(price) = availability::training_cost(kind, player.researched)
        {
            for _ in 0..count {
                let sequence = client.next_sequence;
                batch.trains.push(sequence);
                super::super::orders::send(
                    client,
                    Message::TrainOrder {
                        sequence,
                        building_id: id,
                        kind,
                    },
                );
                client.village.pending_training.record(sequence, id, price);
            }
        }
        here_progress(batch.accepted, !batch.active());
    }
    client.village.here_orders = batch;
}
