use super::*;

#[test]
fn vassal_settings_are_validated_owned_and_saved() {
    let (mut w, vassal, _) = setup();
    let owner = PlayerId(0);
    let settings = crate::VassalSettings::new(23, 84, 71);
    assert_eq!(
        w.issue_vassal_settings(PlayerId(1), vassal, settings),
        Err(EconomyError::NotOwner)
    );
    assert_eq!(
        w.issue_vassal_settings(owner, vassal, crate::VassalSettings::new(23, 101, 71)),
        Err(EconomyError::InvalidVassalSettings)
    );
    assert_eq!(
        w.vassal_status(vassal).unwrap().settings,
        crate::VassalSettings::default()
    );
    w.issue_vassal_settings(owner, vassal, settings).unwrap();
    let (restored, _) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
    assert_eq!(restored.vassal_status(vassal).unwrap().settings, settings);
}
