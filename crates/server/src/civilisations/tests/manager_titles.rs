//! Every imported civilisation names every manager role, and its managers have art (#1977).
use super::super::{homelands::HOMELANDS, imported::manager_art_units};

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
    assert!(manager_art_units("Britons").contains(&1669));
    assert!(manager_art_units("Wei").contains(&1954));
    assert!(!manager_art_units("Britons").contains(&1954));
}
