//! Office mode for idle villagers (issue 1524 W2 item 4): in a domain no
//! person watches, idle villagers take the domain's known offers in bulk
//! after one full search, without a map search each.

use super::*;
use crate::HumanView;

/// Twenty villagers of a Steward's wood realm (`kingdom::wood_realm`); a person at seat 1 looks at the town when `watched`,
/// else far away. Resource searches over six visits, and the villagers then
/// cutting wood.
fn woodcutters(watched: bool) -> (usize, usize) {
    let (mut w, _, ids, node) = super::kingdom::wood_realm(20);
    w.set_human_seats(&[PlayerId(1)]);
    let region = if watched {
        aoe_core::TileRect::from_xywh(node.tile.x - 30, node.tile.y - 20, 80, 60)
    } else {
        aoe_core::TileRect::from_xywh(2_000, 2_000, 64, 36)
    };
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region,
        unit_zoom: true,
    }]);
    let mut searches = 0;
    for _ in 0..6 * STEWARD_RULES_PERIOD {
        w.advance();
        searches += w.steward_work().resource_searches;
    }
    let cutting = ids
        .iter()
        .filter(|&&id| w.gathering_kind(id) == Some(ResourceKind::Wood))
        .count();

    (searches, cutting)
}

const STEWARD_RULES_PERIOD: u32 = crate::STEWARD_RULES.period_ticks as u32;

#[test]
fn an_unwatched_domain_employs_its_idle_villagers_without_a_search_each() {
    let (watched_searches, watched) = woodcutters(true);
    let (searches, cutting) = woodcutters(false);
    assert!(watched >= 10, "watched: {watched} cutting wood");
    assert!(
        cutting * 5 >= watched * 4,
        "unwatched {cutting} cutting wood against watched {watched}"
    );
    assert!(
        searches * 2 <= watched_searches,
        "searches: unwatched {searches} against watched {watched_searches}"
    );
}
