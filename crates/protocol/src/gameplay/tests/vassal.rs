use super::*;

#[test]
fn vassal_report_has_current_golden_wire_and_bounded_counts() {
    let report = crate::VassalReport {
        settings: [45, 50, 65],
        effects: crate::VassalEffects {
            fortifications: [[6, 3], [40, 22], [5, 2]],
            ring_radius: 70,
            road_tiles_left: 40,
            surveying_roads: true,
            builders: 8,
            builder_limit: 10,
            foundation_limit: 24,
        },
        current: crate::VassalJobs::default(),
        planned: crate::VassalJobs {
            count: 76,
            recent: [
                Some(crate::VassalJob {
                    kind: BuildingKind::WatchTower,
                    tile: TileCoord::new(20, 21),
                }),
                None,
                None,
            ],
        },
        finished: crate::VassalJobs::default(),
        military: 20,
        squads: [[6, 0, 0], [0, 0, 7], [0, 7, 0], [0; 3], [0; 3]],
        developed: false,
        alert: true,
        next: Some(BuildingKind::WatchTower),
        wait: 0,
        completed: 1,
        total: 77,
        responding: 1,
    };
    assert_eq!(
        postcard::to_allocvec(&report).unwrap(),
        [
            20, 0, 1, 1, 14, 0, 1, 77, 1, 45, 50, 65, 6, 3, 40, 22, 5, 2, 70, 40, 1, 8, 10, 24, 0,
            0, 0, 0, 76, 1, 14, 40, 42, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 7, 0, 7, 0, 0, 0, 0, 0, 0,
            0,
        ]
    );
    let mut b = GameplayBuildingState {
        id: EntityId(2),
        player: PlayerId(0),
        kind: BuildingKind::Castle,
        footprint: TileRect::from_xywh(10, 10, 4, 4),
        construction: ConstructionState::Complete,
        progress_permille: 1000,
        hp: 4800,
        max_hp: 4800,
        los: 11,
        food_remaining: None,
        production_queue: vec![],

        last_hit: None,
        age: Age::Castle,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        garrison: vec![],
        bridge_span: None,
    };
    b.kind = BuildingKind::Castle;
    b.garrison = vec![GarrisonUnitState {
        id: EntityId(99),
        kind: UnitKind::Vassal,
        hp: 75,
        max_hp: 75,
        steward: None,
        vassal: Some(report),
    }];
    let msg = |b| ServerMessage::Snapshot {
        revision: 1,
        tick: Tick(0),
        units: vec![],
        buildings: vec![b],
        players: vec![],
    };
    assert!(encode_server(&msg(b.clone())).is_ok());
    b.garrison[0].vassal.as_mut().unwrap().military = 21;
    assert!(encode_server(&msg(b.clone())).is_err());
    b.garrison[0].vassal.as_mut().unwrap().military = 20;
    b.garrison[0].vassal.as_mut().unwrap().squads[0][0] = 255;
    assert!(encode_server(&msg(b.clone())).is_err());
    let report = b.garrison[0].vassal.as_mut().unwrap();
    report.squads[0][0] = 6;
    report.settings[1] = 101;
    assert!(encode_server(&msg(b.clone())).is_err());
    let report = b.garrison[0].vassal.as_mut().unwrap();
    report.settings[1] = 50;
    report.effects.fortifications[0][1] = 7;
    assert!(encode_server(&msg(b.clone())).is_err());
    let report = b.garrison[0].vassal.as_mut().unwrap();
    report.effects.fortifications[0][1] = 3;
    report.planned.count = 0;
    assert!(encode_server(&msg(b)).is_err());
}

#[test]
fn vassal_settings_order_has_the_current_golden_wire_form() {
    let order = ClientMessage::VassalSettingsOrder {
        sequence: 1,
        vassal_id: EntityId(2),
        settings: [0, 73, 100],
    };
    let wire = encode_client(&order).unwrap();
    assert_eq!(wire, [35, 1, 2, 0, 73, 100]);
    assert_eq!(decode_client(&wire).unwrap(), order);
    for settings in [[101, 50, 50], [50, 101, 50], [50, 50, 101]] {
        let [a, b, c] = settings;
        assert!(decode_client(&[35, 1, 2, a, b, c]).is_err());
    }
}
