//! Seated Stewards and Vassals and all Governors for the far view's cards.
use super::super::village;
use aoe_core::{EntityId, PlayerId, TileRect};
use aoe_protocol::{
    BuildingKind, ConstructionState, GameplayBuildingState, GameplayUnitState, UnitKind,
};

/// One record per seated Steward, Vassal and Governor of the own, complete
/// buildings, and per own Governor or Steward without a seat who walks the map.
/// A Steward row is `[0, building (-1 walking), unit, x, y, residents (-1
/// unknown), headcount cap, 0, 0, selected]`;
/// a Vassal row is `[1, building, unit, x, y, current work kind (-1 none),
/// work tile x, work tile y, jobs in progress, selected]`; a Governor row is
/// `[2, building (-1 walking), unit, x, y, Stewards (-1 unknown), food, wood,
/// gold and stone the province brought in over the last minute]`.
pub(super) fn records<'a>(
    buildings: impl IntoIterator<Item = &'a GameplayBuildingState>,
    walking: &[&GameplayUnitState],
    owner: PlayerId,
    selected: Option<EntityId>,
) -> Vec<f64> {
    let mut values = Vec::new();
    let mut push = |role: f64, building: f64, unit: EntityId, at: [f64; 2], rest: [f64; 5]| {
        values.extend([role, building, f64::from(unit.0), at[0], at[1]]);
        values.extend(rest);
    };
    for b in buildings {
        if b.player != owner || b.hp == 0 || b.construction != ConstructionState::Complete {
            continue;
        }
        let seat = f64::from(b.id.0);
        let at = village::building_center(b);
        let chosen = f64::from(u8::from(selected == Some(b.id)));
        for g in b.garrison.iter().filter(|g| g.hp > 0) {
            match (g.kind, b.kind) {
                (UnitKind::Steward, BuildingKind::TownCenter) => {
                    let residents = g.steward.map_or(-1.0, |r| f64::from(r.residents));
                    let cap = g.steward.map_or(100.0, |r| f64::from(r.cap));
                    push(0.0, seat, g.id, at, [residents, cap, 0.0, 0.0, chosen]);
                }
                (UnitKind::Vassal, BuildingKind::Castle) => {
                    let work = g.vassal.map(|r| r.current);
                    let job = work.and_then(|w| w.recent.iter().flatten().next().copied());
                    let rest = [
                        job.map_or(-1.0, |j| f64::from(j.kind as u8)),
                        job.map_or(0.0, |j| f64::from(j.tile.x)),
                        job.map_or(0.0, |j| f64::from(j.tile.y)),
                        work.map_or(0.0, |w| f64::from(w.count)),
                        chosen,
                    ];
                    push(1.0, seat, g.id, at, rest);
                }
                (UnitKind::Governor, _) => {
                    let stewards = g.governor.map_or(-1.0, |r| f64::from(r.stewards));
                    let [food, wood, gold, stone] =
                        g.governor.map_or([0.0; 4], |r| r.income.map(f64::from));
                    push(2.0, seat, g.id, at, [stewards, food, wood, gold, stone]);
                }
                _ => {}
            }
        }
    }
    for u in walking {
        let at = u.position.as_tiles();
        let role = if u.kind == UnitKind::Steward {
            0.0
        } else {
            2.0
        };
        push(role, -1.0, u.id, at, [-1.0, 0.0, 0.0, 0.0, 0.0]);
    }
    values
}

/// The ground whose men the client would see leave: the streamed region
/// `[x0, y0, x1, y1]`, a step inside its edges except where the map ends. Empty
/// while there is no subscription.
pub(super) fn watched(region: Option<TileRect>, size: [i32; 2]) -> Vec<f64> {
    /// Further than any unit walks between two reports.
    const STEP: i32 = 4;
    region.map_or_else(Vec::new, |r| {
        let low = |edge: i32| if edge <= 0 { edge } else { edge + STEP };
        let high = |edge: i32, end: i32| if edge >= end { edge } else { edge - STEP };
        [
            low(r.min.x),
            low(r.min.y),
            high(r.max.x, size[0]),
            high(r.max.y, size[1]),
        ]
        .map(f64::from)
        .to_vec()
    })
}

/// Province ids in which one of the own Governors is seated.
pub(super) fn governed<'a>(
    buildings: impl IntoIterator<Item = &'a GameplayBuildingState>,
    owner: PlayerId,
) -> Vec<f64> {
    buildings
        .into_iter()
        .filter(|b| b.player == owner && b.hp > 0)
        .flat_map(|b| &b.garrison)
        .filter(|g| g.kind == UnitKind::Governor && g.hp > 0)
        .filter_map(|g| g.governor.map(|report| report.province as f64))
        .collect()
}

#[cfg(test)]
#[path = "seats_tests.rs"]
mod tests;
