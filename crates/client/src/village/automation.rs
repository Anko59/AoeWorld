//! Presentation and selection orders for authoritative cavalry scouting.
use super::{Client, orders::send, owner};
use aoe_protocol::GameplayClientMessage as Message;

#[inline(never)]
pub(super) fn state(client: &Client) -> [f64; 3] {
    tally(client.selected.units.iter().filter_map(|id| {
        let unit = client.units.get(id)?;
        (unit.player == owner(client) && unit.hp > 0).then_some((
            unit.can_auto_scout,
            unit.auto_scout,
            rests(unit),
        ))
    }))
}

/// A scout is idle only when it can reach no more unexplored ground.
fn rests(unit: &aoe_protocol::GameplayUnitState) -> bool {
    unit.auto_scout && unit.task == aoe_protocol::UnitTask::Idle && !unit.moving && !unit.planning
}

/// `[eligible, scouting, resting]` over the living units of the player that are
/// selected, each (can_auto_scout, auto_scout, nothing left to explore).
pub(super) fn tally(units: impl IntoIterator<Item = (bool, bool, bool)>) -> [f64; 3] {
    let mut counts = [0.0; 3];
    for (eligible, scouting, resting) in units {
        if eligible {
            counts[0] += 1.0;
            counts[1] += f64::from(u8::from(scouting));
            counts[2] += f64::from(u8::from(resting));
        }
    }
    counts
}

pub(super) fn toggle(client: &mut Client) {
    let counts = state(client);
    let enabled = counts[1] < counts[0];
    let scouts = client
        .selected
        .units
        .iter()
        .copied()
        .filter(|id| {
            client.units.get(id).is_some_and(|unit| {
                unit.player == owner(client) && unit.hp > 0 && unit.can_auto_scout
            })
        })
        .collect::<Vec<_>>();
    for unit_ids in scouts.chunks(aoe_core::MAX_FORMATION_MEMBERS) {
        let sequence = client.next_sequence;
        send(
            client,
            Message::AutoScoutOrder {
                sequence,
                unit_ids: unit_ids.to_vec(),
                enabled,
            },
        );
    }
}
