//! The frozen late games on the first page: the same games, every night.
use super::layout::{Point, chart, section as part, show};
use crate::site::{
    Site,
    game::{number, text},
    look::Sheet,
    store::Row,
};
use std::collections::BTreeMap;

/// The cost of each list, night after night: a line for each. Nights that spread their counted
/// ticks otherwise than the newest do not compare with it and are left out.
fn lines(site: &Site) -> Vec<(String, Vec<Point>)> {
    let over = |night: &Row| number(night, "over").unwrap_or(0.0);
    let newest = site.nights.iter().max_by_key(|night| text(night, "when"));
    let newest = newest.map(over);
    let mut lists: BTreeMap<&str, (String, Vec<Point>)> = BTreeMap::new();
    for night in site.nights.iter().filter(|n| Some(over(n)) == newest) {
        let Some(cost) = number(night, "per_tick") else {
            continue;
        };
        let units = show(number(night, "units"), "");
        let list = lists
            .entry(text(night, "list"))
            .or_insert_with(|| (format!("{}, {units} units", text(night, "place")), vec![]));
        list.1.push(Point {
            at: text(night, "when").to_owned(),
            value: (cost / 1e6).round(),
            tip: format!("commit {}", text(night, "sha")),
        });
    }
    lists.into_values().collect()
}

/// Their chart, once a night was measured.
pub(super) fn section(html: &mut String, sheet: &mut Sheet, site: &Site) {
    let nights = lines(site);
    if nights.is_empty() {
        return;
    }
    let replayed = chart(
        sheet,
        "nights",
        "One tick of the same late games",
        "all threads; only the code changes from night to night",
        "million instructions",
        Some("lower"),
        nights,
    );
    part(
        html,
        "replay",
        "The same late games, every night",
        "Two late games are kept as they stood and played again each night. When one costs a tenth more than on the cheapest of the seven nights before, the night fails and the scale roadmap says so.",
        &replayed,
    );
}
