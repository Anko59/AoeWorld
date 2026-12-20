aoe_core::define_unit_kinds!();

#[test]
fn roster_preserves_wire_boundaries_and_named_round_trips() {
    for (code, kind) in UnitKind::ALL.into_iter().enumerate() {
        assert_eq!(UnitKind::from_code(code as u16), Some(kind));
        let name = serde_json::to_string(&kind).unwrap();
        assert_eq!(serde_json::from_str::<UnitKind>(&name).unwrap(), kind);
    }
    assert_eq!(UnitKind::Spy as u16, 66);
    assert_eq!(UnitKind::from_code(73), UnitKind::from_imported_land(0));
    assert_eq!(UnitKind::from_code(393), UnitKind::from_imported_naval(0));
    assert_eq!(UnitKind::from_code(417), None);
}
