//! Every imported civilisation names every manager role, and its managers have art (#1977).
use super::super::{homelands::HOMELANDS, imported::manager_art_units};

#[test]
fn every_civilisation_streams_its_managers_with_the_roster() {
    for (civ, _) in HOMELANDS {
        let units = manager_art_units(civ);
        // King, monk, merchant, envoy and four heroes.
        assert!(
            units.is_superset(&[434, 125, 1572, 1186].into()),
            "{civ}: {units:?}"
        );
        let general = aoe_core::manager_art_unit(civ, "General").unwrap();
        assert!(units.contains(&general));
        assert_eq!(units.len(), 8, "{civ}: {units:?}");
    }
    assert!(manager_art_units("Britons").contains(&200));
    assert!(manager_art_units("Wei").contains(&1954));
    assert!(!manager_art_units("Britons").contains(&1954));
}

#[test]
fn land_fleet_and_council_titles_stay_with_their_heroes() {
    use aoe_core::manager_title;
    assert_eq!(manager_title(None, "General"), Some("General"));
    assert_eq!(manager_title(None, "Captain"), Some("Captain"));
    assert_eq!(manager_title(None, "Admiral"), Some("Admiral"));
    assert_eq!(manager_title(None, "High Admiral"), Some("High Admiral"));
    assert_eq!(
        manager_title(Some("Byzantines"), "Captain"),
        Some("Domestikos")
    );
    assert_eq!(
        manager_title(Some("Byzantines"), "Admiral"),
        Some("Drungarios")
    );
    assert_eq!(
        manager_title(Some("Portuguese"), "High Admiral"),
        Some("Almirante")
    );
}
