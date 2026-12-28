aoe_core::define_unit_kinds!();

#[test]
fn roster_preserves_wire_boundaries_and_named_round_trips() {
    for (code, kind) in UnitKind::ALL.into_iter().enumerate() {
        assert_eq!(UnitKind::from_code(code as u16), Some(kind));
        let name = serde_json::to_string(&kind).unwrap();
        assert_eq!(serde_json::from_str::<UnitKind>(&name).unwrap(), kind);
    }
    assert_eq!(UnitKind::Spy as u16, 66);
    assert_eq!(UnitKind::from_code(75), UnitKind::from_imported_land(0));
    assert_eq!(UnitKind::from_code(395), UnitKind::from_imported_naval(0));
    assert_eq!(UnitKind::from_code(419), None);
}

#[test]
fn the_complete_command_space_round_trips_without_narrowing() {
    assert_eq!(std::mem::size_of::<UnitKind>(), 2);
    for (index, kind) in UnitKind::CODES.iter().copied().enumerate() {
        let code = u16::try_from(index).unwrap();
        assert_eq!(UnitKind::from_code(code), Some(kind));
        assert_eq!(kind as u16, code);
        assert_eq!(
            kind.is_naval(),
            matches!(kind.default_class(), Some(2 | 20..=22)) || index >= 395
        );
    }
}

aoe_core::define_building_kinds!();

#[test]
fn the_king_has_a_place_in_each_capital_and_no_trainer_or_upkeep() {
    assert_eq!(UnitKind::from_code(74), Some(UnitKind::King));
    assert_eq!(UnitKind::King.food_upkeep_weight(), 0);
    for kind in BuildingKind::ALL {
        assert!(!kind.may_train(UnitKind::King));
        assert_eq!(
            kind.admits(UnitKind::King),
            matches!(
                kind,
                BuildingKind::TownCenter | BuildingKind::Castle | BuildingKind::Wonder
            )
        );
    }
}

#[test]
fn the_two_actor_catalogues_never_share_a_key() {
    let mut keys = std::collections::BTreeSet::new();
    for kind in UnitKind::CODES {
        assert!(keys.insert(kind.actor_key()));
    }
    for kind in BuildingKind::CODES {
        assert!(keys.insert(kind.actor_key()));
    }
    for kind in BuildingKind::ALL {
        let (name, portrait) = kind.identity().unwrap();
        assert!(!name.is_empty());
        assert_eq!(
            portrait.is_none(),
            matches!(kind, BuildingKind::Road | BuildingKind::Bridge)
        );
    }
}

/// No menu, selection or counter may show a group called "Other".
#[test]
fn every_built_in_unit_has_a_class_of_its_own() {
    for kind in UnitKind::ALL {
        assert_ne!(
            kind.class(kind.default_class()),
            aoe_core::UnitClass::Other,
            "{kind:?}"
        );
    }
}
