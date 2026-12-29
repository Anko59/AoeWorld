//! What each civilisation calls its managers (#1977). The table is the browser's
//! `web/interface/hierarchy/titles.js`, resolved at build time; a civilisation the
//! table does not know (or none) uses the generic English role names.
pub(crate) mod art;
include!(concat!(env!("OUT_DIR"), "/titles.rs"));

fn row(
    civ: &str,
) -> Option<&'static (
    &'static str,
    &'static str,
    [&'static str; TITLE_ROLES.len()],
)> {
    CIV_TITLES
        .binary_search_by(|(name, _, _)| (*name).cmp(civ))
        .ok()
        .map(|index| &CIV_TITLES[index])
}

/// The cultural group a civilisation's titles come from.
pub fn civilisation_group(civ: &str) -> Option<&'static str> {
    row(civ).map(|(_, group, _)| *group)
}

/// The title of `role` (its generic English name) in `civ`; `None` for an unknown role.
pub fn manager_title(civ: Option<&str>, role: &str) -> Option<&'static str> {
    let index = TITLE_ROLES.iter().position(|name| *name == role)?;
    Some(
        civ.and_then(row)
            .map_or(GENERIC_TITLES[index], |(_, _, titles)| titles[index]),
    )
}
