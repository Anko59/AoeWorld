//! Every imported civilisation names every manager role, and its managers have art (#1977).
use super::super::{homelands::HOMELANDS, imported::manager_art_units};
use aoe_core::{GENERIC_TITLES, TITLE_ROLES, civilisation_group, manager_title};

#[test]
fn every_imported_civilisation_has_a_title_for_every_role() {
    assert_eq!(HOMELANDS.len(), 62);
    for (civ, _) in HOMELANDS {
        assert!(
            civilisation_group(civ).is_some(),
            "{civ} has no title group"
        );
        for role in TITLE_ROLES {
            let title = manager_title(Some(civ), role).unwrap();
            assert!(!title.is_empty(), "{civ} {role}");
        }
        // Governor is the title the owner asked each civilisation to choose.
        let governor = TITLE_ROLES
            .iter()
            .position(|role| *role == "Governor")
            .unwrap();
        assert_ne!(
            manager_title(Some(civ), "Governor"),
            Some(GENERIC_TITLES[governor]),
            "{civ} keeps the generic Governor title"
        );
    }
}

#[test]
fn the_title_table_names_only_imported_civilisations() {
    for (civ, _, _) in aoe_core::CIV_TITLES {
        assert!(HOMELANDS.iter().any(|(name, _)| name == civ), "{civ}");
    }
    assert_eq!(aoe_core::CIV_TITLES.len(), HOMELANDS.len());
}

#[test]
fn every_civilisation_streams_its_managers_with_the_roster() {
    for (civ, _) in HOMELANDS {
        let units = manager_art_units(civ);
        // King, monk, merchant, envoy and three heroes.
        assert!(
            units.is_superset(&[434, 125, 1572, 1186].into()),
            "{civ}: {units:?}"
        );
        assert_eq!(units.len(), 7, "{civ}: {units:?}");
    }
    assert!(manager_art_units("Japanese").contains(&1180));
    assert!(manager_art_units("Ethiopians").contains(&1035));
    assert!(manager_art_units("Britons").contains(&1669));
    assert!(!manager_art_units("Britons").contains(&1180));
}
