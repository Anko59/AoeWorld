//! The words of the metrics pages: a plain name, a theme and a unit for what
//! `gates/benchmark/rows.json` tracks under technical ones, which stay beside
//! them in small. A row without a line here keeps its own label.
use super::game::{Tracked, group_of};

/// Path, name, unit. The first eight are the ones that say how the game does.
const NAMES: [(&str, &str, &str); 51] = [
    (
        "cost.counted.per_tick_per_unit",
        "Server work for one unit",
        "instructions a tick",
    ),
    ("cost.tick_ms.p95", "Time of a slow tick", "ms"),
    (
        "viewer.bytes_per_tick",
        "Sent to one player",
        "bytes a tick",
    ),
    ("size.units", "Units alive at the end", "units"),
    ("arrival.arrived_permille", "Orders that arrive", ""),
    (
        "arrival.order_to_arrival_ticks.p95",
        "From order to arrival, slow case",
        "ticks",
    ),
    (
        "size.idle_villagers_permille",
        "Villagers standing idle",
        "",
    ),
    ("economy.delivered_total", "Resources delivered", ""),
    (
        "cost.counted.per_tick",
        "Server work in all",
        "instructions a tick",
    ),
    (
        "cost.counted.per_tick_main",
        "Server work on the main thread",
        "instructions a tick",
    ),
    (
        "cost.counted.slice_ticks",
        "Ticks that were counted",
        "ticks",
    ),
    ("cost.tick_seconds", "Time spent in ticks", "s"),
    ("cost.peak_memory_mib", "Most memory used", "MiB"),
    (
        "cost.viewer_ms.fanout_wait",
        "Viewers: waiting for their turn",
        "ms",
    ),
    (
        "cost.viewer_ms.viewers",
        "Viewers: keeping their state",
        "ms",
    ),
    ("cost.viewer_ms.frame", "Viewers: listing the units", "ms"),
    (
        "cost.viewer_ms.session_views",
        "Viewers: each one's view",
        "ms",
    ),
    ("cost.viewer_ms.delivery", "Viewers: sending", "ms"),
    ("efficiency.per_arrival", "Time for one arrival", "ms"),
    (
        "efficiency.per_thousand_resources_delivered",
        "Time for 1,000 resources",
        "ms",
    ),
    ("efficiency.per_hit", "Time for one hit", "ms"),
    (
        "efficiency.per_unit_produced",
        "Time for one new unit",
        "ms",
    ),
    ("size.villagers", "Villagers at the end", "villagers"),
    ("size.buildings", "Buildings at the end", "buildings"),
    ("size.visible_tiles", "Land the players see", "tiles"),
    ("size.completed_town_centers", "Town Centers at the end", ""),
    ("size.units_produced", "New units", "units"),
    ("size.buildings_produced", "New buildings", "buildings"),
    (
        "size.technologies_researched",
        "Technologies researched",
        "",
    ),
    ("size.ages_advanced", "Ages reached", ""),
    ("size.units_in_detail", "Units played in full", "units"),
    (
        "size.units_as_groups",
        "Units on land nobody watches",
        "units",
    ),
    ("size.trees_felled", "Trees opened by woodcutters", "trees"),
    ("arrival.orders_given", "Orders to move", "orders"),
    ("arrival.orders_arrived", "Orders arrived", "orders"),
    ("arrival.orders_abandoned", "Orders given up", "orders"),
    (
        "arrival.order_to_arrival_ticks.p50",
        "From order to arrival, usual case",
        "ticks",
    ),
    (
        "arrival.order_to_first_step_ticks.p50",
        "From order to first step, usual case",
        "ticks",
    ),
    (
        "arrival.order_to_first_step_ticks.p95",
        "From order to first step, slow case",
        "ticks",
    ),
    ("planning.route_searches", "Searches for a way", "searches"),
    ("planning.stuck", "Orders stuck on the way", "orders"),
    (
        "planning.waiting_peak",
        "Most units waiting for a way",
        "units",
    ),
    (
        "planning.wait_p95_ticks_peak",
        "Longest wait for a way, slow case",
        "ticks",
    ),
    (
        "planning.failed_searches",
        "Searches that found no way",
        "searches",
    ),
    ("fights.hits", "Hits landed", "hits"),
    ("fights.kills", "Kills", ""),
    ("fights.losses", "Units and buildings lost", ""),
    ("necks.watched", "Narrow passages on the map", "passages"),
    ("necks.crossed", "Units through narrow passages", "units"),
    (
        "necks.crossed_per_minute_peak",
        "Units through narrow passages, busiest minute",
        "units",
    ),
    (
        "necks.standing_still_inside_ticks",
        "Longest stand inside a narrow passage",
        "ticks",
    ),
];
pub(crate) const IMPORTANT: usize = 8;

/// The themes of a stage page, in their order.
pub(crate) const THEMES: [&str; 10] = [
    "Speed of the server",
    "What a player receives",
    "Size of the game",
    "Orders and ways",
    "Economy",
    "Towns and their workers",
    "Armies on the move",
    "Fights",
    "Managers and computer players",
    "Everything else",
];

/// Counters are named after the code that counts them: the first word found decides.
const COUNTERS: [(&str, usize); 58] = [
    ("governor", 8),
    ("abbot", 8),
    ("steward", 8),
    ("ranger", 8),
    ("general", 8),
    ("ai_", 8),
    ("vassal", 8),
    ("held_", 7),
    ("clash", 7),
    ("outpost", 7),
    ("sortie", 7),
    ("splash", 7),
    ("weapon", 7),
    ("reformed", 7),
    ("resuming", 7),
    ("rallies", 7),
    ("sector", 7),
    ("scout_reports", 7),
    ("buildings_passed", 7),
    ("castle", 7),
    ("villagers_lost", 7),
    ("field_steps", 7),
    ("warship", 7),
    ("route_work", 3),
    ("local_starts", 3),
    ("ship_courses", 3),
    ("ride_refused", 6),
    ("column", 6),
    ("group", 6),
    ("formation", 6),
    ("pass_", 6),
    ("movers", 6),
    ("members", 6),
    ("collective", 6),
    ("strategic", 6),
    ("muster", 6),
    ("escort", 6),
    ("survey_legs", 6),
    ("overflow", 6),
    ("shore", 6),
    ("rank_turns", 6),
    ("labour", 5),
    ("wood", 5),
    ("tree", 5),
    ("timber", 5),
    ("hired", 5),
    ("hiring", 5),
    ("commute", 5),
    ("trips", 5),
    ("crew", 5),
    ("builders", 5),
    ("farm", 5),
    ("town", 5),
    ("sites", 5),
    ("survey", 5),
    ("post", 5),
    ("trade", 4),
    ("upkeep", 4),
];

/// Rows that also move when the game gives fewer short orders (#2398): neither
/// side is better until their counter is replaced.
const MIXED: [&str; 2] = [
    "arrival.arrived_permille",
    "arrival.order_to_arrival_ticks.p95",
];
const MIXED_NOTE: &str = "Also moves when the game gives fewer short orders, so a rise or fall is not better or worse by itself.";

/// What to know before reading a row's movement; such a row has no better side.
pub(crate) fn caution(path: &str) -> &'static str {
    if MIXED.contains(&path) {
        MIXED_NOTE
    } else {
        ""
    }
}

/// A row in plain words.
pub(crate) struct Plain {
    pub(crate) name: String,
    pub(crate) unit: &'static str,
    /// Its turn among the important rows.
    pub(crate) important: Option<usize>,
    pub(crate) theme: usize,
}

fn theme(path: &str, kind: Option<&str>) -> usize {
    let first = path.split('.').next().unwrap_or("");
    match first {
        "cost" | "efficiency" => 0,
        "viewer" => 1,
        "size" => 2,
        "arrival" | "planning" | "necks" => 3,
        "economy" => 4,
        "fights" => 7,
        "management" | "ai_commands" => 8,
        "counters" => COUNTERS
            .iter()
            .find(|(word, _)| path.contains(word))
            .map_or(9, |(_, theme)| *theme),
        _ if group_of(path, kind) == "Management" => 8,
        _ => 9,
    }
}

/// The label without its remark in brackets, with a capital.
fn short(label: &str) -> String {
    let text = label.split(" (").next().unwrap_or(label);
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

pub(crate) fn plain(row: &Tracked) -> Plain {
    let known = NAMES.iter().position(|(path, ..)| *path == row.path);
    Plain {
        name: known.map_or_else(|| short(&row.label), |at| NAMES[at].1.to_owned()),
        unit: known.map_or("", |at| NAMES[at].2),
        important: known.filter(|at| *at < IMPORTANT),
        theme: theme(&row.path, row.kind.as_deref()),
    }
}

/// Whether a row counts things of the whole game, so that dividing it by the
/// units alive says something: not a share, a time of one order or a rate.
pub(crate) fn per_unit(path: &str) -> bool {
    !(path.ends_with("_permille")
        || path.contains(".p50")
        || path.contains(".p95")
        || path.contains("p95_")
        || path.contains("per_unit")
        || path.starts_with("efficiency.")
        || path.contains("per_minute")
        || (path.contains("_ticks") && !path.starts_with("counters."))
        || path == "size.units")
}

#[cfg(test)]
mod tests {
    use super::{Plain, caution, per_unit, plain};
    use crate::site::game::tracked;

    fn row(path: &str, label: &str) -> Plain {
        let text = serde_json::json!({"rows": [{"path": path, "label": label}]}).to_string();
        plain(&tracked(&text).unwrap()[0])
    }

    #[test]
    fn a_known_row_has_plain_words_and_another_its_label_without_the_remark() {
        let known = row(
            "cost.counted.per_tick_per_unit",
            "instructions per tick per unit alive",
        );
        assert_eq!(
            (known.name.as_str(), known.important),
            ("Server work for one unit", Some(0))
        );
        let other = row(
            "counters.column_turns",
            "unwatched column turns (each of them)",
        );
        assert_eq!(
            (other.name.as_str(), other.important, other.theme),
            ("Unwatched column turns", None, 6)
        );
        assert_eq!(row("counters.labour_rounds", "x").theme, 5);
        assert_eq!(row("unheard.of", "x").theme, 9);
    }

    #[test]
    fn the_arrival_rows_carry_their_caution() {
        assert!(caution("arrival.arrived_permille").contains("fewer short orders"));
        assert_eq!(caution("cost.tick_ms.p95"), "");
    }

    #[test]
    fn only_counts_of_the_whole_game_are_divided_by_its_units() {
        assert!(per_unit("cost.counted.per_tick") && per_unit("planning.route_searches"));
        for path in [
            "size.units",
            "arrival.arrived_permille",
            "cost.tick_ms.p95",
            "planning.wait_p95_ticks_peak",
            "necks.standing_still_inside_ticks",
            "necks.crossed_per_minute_peak",
        ] {
            assert!(!per_unit(path), "{path}");
        }
    }
}
