//! The pages of the site, each a whole HTML file.
pub(crate) mod delivery;
mod game;
pub(crate) mod layout;
mod ops;

use super::{Site, unseen};

/// Every page: file name and HTML.
pub(crate) fn render(site: &Site) -> Vec<(String, String)> {
    let page = |file: &str, title: &str, body: String| {
        (file.to_owned(), layout::page(file, title, site, &body))
    };
    let mut today = String::new();
    game::today(site, &mut today);
    let mut pages = vec![page("index.html", "AoeWorld: today", today)];
    for index in 0..3 {
        let (title, body) = game::stage(site, index);
        pages.push(page(layout::NAV[index + 1].0, &title, body));
    }
    pages.push(page(
        "cost.html",
        "Instructions per tick, by part of the tick",
        ops::cost(site),
    ));
    pages.push(page(
        "browser.html",
        "Browser: bundle size and what it draws",
        ops::browser(site),
    ));
    pages.push(page("ci.html", "CI health on dev", ops::ci(site)));
    pages.push(page("delivery.html", "Delivery", delivery::delivery(site)));
    pages.push(page(
        "contributors.html",
        "Contributors",
        delivery::contributors(site),
    ));
    if !site.unseen.is_empty() {
        pages.push(page(
            layout::UNSEEN,
            "What unseen land costs us",
            unseen::page::body(&site.unseen),
        ));
    }
    pages
}
