use super::*;
mod alternatives;
mod many_domains;

fn squared(a: TileCoord, b: TileCoord) -> u64 {
    let dx = i64::from(a.x - b.x);
    let dy = i64::from(a.y - b.y);
    (dx * dx + dy * dy) as u64
}

fn bounded(work: crate::StewardWork) {
    // Extend with explicit finder block/node visits and a many-domain attack
    // when those real counters exist; no future metrics API is invented here.
    // Orders, searches and site checks follow the events of each visit; only
    // the census of a newly active domain keeps a per-visit bound.
    let rules = crate::STEWARD_RULES;
    assert!(work.unit_visits <= work.domains * rules.unit_visits_per_domain);
    assert!(work.building_visits <= work.domains * rules.building_visits_per_domain);
}
