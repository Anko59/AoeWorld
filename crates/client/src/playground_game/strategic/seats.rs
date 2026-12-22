//! Seated Stewards and Vassals for the far view's seat medallions.
use super::super::village;
use aoe_core::{EntityId, PlayerId};
use aoe_protocol::{BuildingKind, ConstructionState, GameplayBuildingState, UnitKind};

/// Numbers per seat record.
pub(super) const SEAT_FIELDS: usize = 10;

/// One record per own, complete Town Center with a seated Steward and Castle
/// with a seated Vassal. A Steward row is
/// `[0, building, unit, x, y, residents (-1 unknown), headcount cap, 0, 0,
/// selected]`;
/// a Vassal row is `[1, building, unit, x, y, current work kind (-1 none),
/// work tile x, work tile y, jobs in progress, selected]`.
pub(super) fn records(
    buildings: &[GameplayBuildingState],
    owner: PlayerId,
    selected: Option<EntityId>,
) -> Vec<f64> {
    let mut values = Vec::new();
    for b in buildings {
        if b.player != owner || b.hp == 0 || b.construction != ConstructionState::Complete {
            continue;
        }
        let (office, vassal) = match b.kind {
            BuildingKind::TownCenter => (UnitKind::Steward, false),
            BuildingKind::Castle => (UnitKind::Vassal, true),
            _ => continue,
        };
        let Some(seated) = b.garrison.iter().find(|g| g.kind == office && g.hp > 0) else {
            continue;
        };
        let [x, y] = village::building_center(b);
        let mut row = [0.0; SEAT_FIELDS];
        row[..5].copy_from_slice(&[
            f64::from(u8::from(vassal)),
            f64::from(b.id.0),
            f64::from(seated.id.0),
            x,
            y,
        ]);
        row[9] = f64::from(u8::from(selected == Some(b.id)));
        if vassal {
            let report = seated.vassal;
            let job = report.and_then(|r| r.current.recent.iter().flatten().next().copied());
            row[5] = job.map_or(-1.0, |j| f64::from(j.kind as u8));
            row[6] = job.map_or(0.0, |j| f64::from(j.tile.x));
            row[7] = job.map_or(0.0, |j| f64::from(j.tile.y));
            row[8] = report.map_or(0.0, |r| f64::from(r.current.count));
        } else {
            let report = seated.steward;
            row[5] = report.map_or(-1.0, |r| f64::from(r.residents));
            row[6] = report.map_or(100.0, |r| f64::from(r.cap));
        }
        values.extend(row);
    }
    values
}

/// Province ids in which one of the own Governors is seated.
pub(super) fn governed(buildings: &[GameplayBuildingState], owner: PlayerId) -> Vec<f64> {
    buildings
        .iter()
        .filter(|b| b.player == owner && b.hp > 0)
        .flat_map(|b| &b.garrison)
        .filter(|g| g.kind == UnitKind::Governor && g.hp > 0)
        .filter_map(|g| g.governor.map(|report| report.province as f64))
        .collect()
}
