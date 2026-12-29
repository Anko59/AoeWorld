use super::*;

fn alert(id: u64, kind: AlertKind) -> HierarchyAlert {
    HierarchyAlert {
        id,
        kind,
        urgency: kind.urgency(),
        tick: Tick(40),
        subject: Some(EntityId(7)),
        role: Some(AlertRole::Captain),
        place: AlertPlace {
            tile: TileCoord::new(12, 30),
            province: Some(3),
        },
        text: "Your Captain is engaged in province 3.".into(),
    }
}

fn frame(alerts: Vec<HierarchyAlert>) -> ServerMessage {
    ServerMessage::HierarchyAlerts {
        revision: 2,
        tick: Tick(40),
        alerts,
    }
}

#[test]
fn malformed_alerts_are_refused_on_both_sides_of_the_wire() {
    let mut wrong_urgency = alert(1, AlertKind::TownLost);
    wrong_urgency.urgency = AlertUrgency::Report;
    let mut empty = alert(1, AlertKind::TownLost);
    empty.text.clear();
    let mut long = alert(1, AlertKind::TownLost);
    long.text = "x".repeat(MAX_ALERT_TEXT_BYTES + 1);
    let mut control = alert(1, AlertKind::TownLost);
    control.text = "a\nb".into();
    let mut zero_id = alert(1, AlertKind::TownLost);
    zero_id.id = 0;
    let unsorted = vec![
        alert(5, AlertKind::OrderDone),
        alert(5, AlertKind::OrderDone),
    ];
    let too_many: Vec<_> = (1..=MAX_HIERARCHY_ALERTS as u64 + 1)
        .map(|id| alert(id, AlertKind::OrderDone))
        .collect();
    for alerts in [
        vec![wrong_urgency],
        vec![empty],
        vec![long],
        vec![control],
        vec![zero_id],
        unsorted,
        too_many,
    ] {
        let message = frame(alerts);
        assert!(encode_server(&message).is_err());
        assert!(decode_server(&postcard::to_allocvec(&message).unwrap()).is_err());
    }
    let revision_zero = ServerMessage::HierarchyAlerts {
        revision: 0,
        tick: Tick(1),
        alerts: vec![alert(1, AlertKind::OrderDone)],
    };
    assert!(encode_server(&revision_zero).is_err());
}
