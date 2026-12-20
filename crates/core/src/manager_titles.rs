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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_examples_of_the_story_hold() {
        for (civ, title) in [
            ("Britons", "Earl"),
            ("Franks", "Comte"),
            ("Byzantines", "Strategos"),
            ("Persians", "Satrap"),
            ("Japanese", "Daimyo"),
            ("Mongols", "Noyan"),
        ] {
            assert_eq!(manager_title(Some(civ), "Governor"), Some(title), "{civ}");
        }
    }

    #[test]
    fn unknown_civilisations_and_no_civilisation_use_the_generic_names() {
        for role in TITLE_ROLES {
            assert_eq!(manager_title(None, role), Some(role));
            assert_eq!(manager_title(Some("Atlanteans"), role), Some(role));
        }
        assert_eq!(manager_title(Some("Britons"), "Janitor"), None);
    }

    #[test]
    fn the_table_is_sorted_and_every_title_is_text_a_card_can_show() {
        assert!(CIV_TITLES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for (civ, _, titles) in CIV_TITLES {
            for title in titles {
                assert!(
                    !title.is_empty() && title.len() <= 24 && title.is_ascii(),
                    "{civ}: {title:?}"
                );
            }
        }
    }
}
