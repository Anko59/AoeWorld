//! The owner's hierarchy alerts (#2024): the newest of a player's typed events with a place.
pub use aoe_core::{
    ALERT_DEBOUNCE_SECONDS, AlertKind, AlertPlace, AlertRole, AlertUrgency, HierarchyAlert,
    MAX_ALERT_TEXT_BYTES, MAX_HIERARCHY_ALERTS,
};
use serde::Deserializer;

pub(super) fn bounded_alerts<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Vec<HierarchyAlert>, D::Error> {
    super::economy::bounded::<D, _, MAX_HIERARCHY_ALERTS>(d)
}

/// Ids rise along the list and every alert is well formed.
pub(super) fn valid(alerts: &[HierarchyAlert]) -> bool {
    alerts.len() <= MAX_HIERARCHY_ALERTS
        && alerts.windows(2).all(|pair| pair[0].id < pair[1].id)
        && alerts.iter().all(HierarchyAlert::valid)
}
