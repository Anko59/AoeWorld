//! The pages of the site, each a whole HTML file.
pub(crate) mod delivery;
mod game;
pub(crate) mod layout;
mod nights;
mod ops;
mod today;

use super::{
    Site,
    game::{number, text},
    look::Sheet,
    unseen,
};
use std::collections::BTreeMap;

/// The pull request of each commit of `dev`: number and title.
pub(crate) fn pulls(site: &Site) -> BTreeMap<String, (u64, String)> {
    let entry = |row| {
        let sha = text(row, "sha").get(..8)?.to_owned();
        Some((
            sha,
            (number(row, "number")? as u64, text(row, "title").to_owned()),
        ))
    };
    site.pulls.iter().filter_map(entry).collect()
}

/// Every page: file name and HTML.
pub(crate) fn render(site: &Site) -> Vec<(String, String)> {
    let pulls = pulls(site);
    let whole = |file: &str, title: &str, parts: &dyn Fn(&mut Sheet) -> (String, String)| {
        let places = site.stretches.iter().map(|s| s.place.clone()).collect();
        let mut sheet = Sheet::new(places);
        let (lead, body) = parts(&mut sheet);
        let body = body + &sheet.block(&pulls);
        (
            file.to_owned(),
            layout::page(file, title, site, &lead, &body),
        )
    };
    let page = |file: &str, title: &str, body: &dyn Fn(&mut Sheet) -> String| {
        whole(file, title, &|sheet| (String::new(), body(sheet)))
    };
    let mut pages = vec![whole("index.html", "Are we getting better?", &|sheet| {
        today::today(site, sheet)
    })];
    for (index, (file, title)) in [
        ("stage-early.html", "Early game"),
        ("stage-middle.html", "Middle game"),
        ("stage-late.html", "Late game"),
    ]
    .into_iter()
    .enumerate()
    {
        pages.push(page(file, title, &|sheet| game::stage(site, index, sheet)));
    }
    pages.push(page("cost.html", "Cost by part of the tick", &|sheet| {
        ops::cost(site, sheet)
    }));
    pages.push(page(
        "browser.html",
        "Browser: what is downloaded and drawn",
        &|sheet| ops::browser(site, sheet),
    ));
    pages.push(page("ci.html", "CI health on dev", &|sheet| {
        ops::ci(site, sheet)
    }));
    pages.push(page("delivery.html", "Delivery", &|sheet| {
        delivery::delivery(site, sheet)
    }));
    pages.push(page("contributors.html", "Contributors", &|_| {
        delivery::contributors(site)
    }));
    pages.push(page(super::changes::NAME, "What changed", &|_| {
        super::changes::body(&site.notes, &site.stills)
    }));
    if !site.unseen.is_empty() {
        pages.push(page(
            layout::UNSEEN,
            "What unseen land costs us",
            &|sheet| unseen::page::body(&site.unseen, sheet),
        ));
    }
    pages
}

/// Leaves out the day that is not over yet: just after midnight its figures are one push or none.
pub(crate) fn whole_days<K: AsRef<str> + Ord, V>(days: &mut BTreeMap<K, V>, now: &str) {
    if days.len() > 1 {
        days.retain(|day, _| !now.starts_with(day.as_ref()));
    }
}
