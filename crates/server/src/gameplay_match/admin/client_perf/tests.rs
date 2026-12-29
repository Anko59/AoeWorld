use super::*;
fn report() -> Report {
    let q = [0.0, 1.0, 2.0];
    Report {
        sequence: (1, 0),
        frames: 120,
        frame_ms: [16.0, 32.0, 80.0],
        units_in_view: 12,
        still: Cadence {
            frames: 120,
            max_ms: 80.0,
            over_50_ms: 1,
            over_100_ms: 0,
            histogram: vec![(16, 118), (32, 1), (80, 1)],
        },
        panning: Cadence {
            frames: 0,
            max_ms: 0.0,
            over_50_ms: 0,
            over_100_ms: 0,
            histogram: vec![],
        },
        draw_calls: q,
        renderer: "webgl2".into(),
        card: "GeForce GTX 1660".into(),
        square_ms: 0.7,
        contour: Contour {
            effect_frames: 30,
            plain_frames: 90,
            eligible_instances: 12,
            occluder_instances: 40,
            depth_span: 180.5,
            context_lost: 1,
            context_restored: 1,
        },
        stages_ms: Stages {
            update: q,
            interpolation: q,
            culling: q,
            terrain: q,
            sprites: q,
            ui: q,
            fog: q,
        },
    }
}
#[test]
fn burst_budget_and_deduplication_are_independent_per_seat() {
    let mut reports = Reports::default();
    let first = aoe_protocol::ResumeToken([7; 24]);
    let second = aoe_protocol::ResumeToken([8; 24]);
    let now = Instant::now();
    // An older distinct report can arrive after a newer one, including from
    // another page on the seat. Each report gets at most one admission.
    for sequence in [2, 1, 3, 4] {
        let mut sample = report();
        sample.sequence.0 = sequence;
        assert_eq!(reports.admit(first, sample.sequence, 7, now), Ok(()));
        assert_eq!(
            reports.admit(first, sample.sequence, 7, now),
            Err(StatusCode::TOO_MANY_REQUESTS)
        );
        reports.record(first, sample, 0, now);
    }
    for sequence in 5..100 {
        assert_eq!(
            reports.admit(first, (sequence, 0), 7, now + Duration::from_secs(59)),
            Err(StatusCode::TOO_MANY_REQUESTS)
        );
    }
    assert_eq!(reports.admit(second, (2, 0), 7, now), Ok(()));
    let later = now + Duration::from_secs(120);
    assert_eq!(
        reports.admit(first, (1, 0), 7, later),
        Err(StatusCode::CONFLICT)
    );
    assert_eq!(reports.admit(first, (5, 0), 7, later), Ok(()));
    assert_eq!(reports.recent(7).as_array().unwrap().len(), 1);
    reports
        .by_session
        .get_mut(&first.0)
        .unwrap()
        .latest
        .as_mut()
        .unwrap()
        .at -= Duration::from_secs(120);
    assert_eq!(reports.recent(7), serde_json::json!([]));

    assert_eq!(reports.admit(first, (1, 0), 8, later), Ok(()));
    assert_eq!(reports.by_session.len(), 1);
    assert_eq!(reports.recent(7), serde_json::json!([]));
}

#[test]
fn nonfinite_negative_and_unordered_observations_are_rejected() {
    for q in [
        [f64::NAN, 1.0, 2.0],
        [0.0, 1.0, f64::INFINITY],
        [-1.0, 1.0, 2.0],
        [2.0, 1.0, 3.0],
        [0.0, 1.0, 600_001.0],
    ] {
        let mut sample = report();
        sample.stages_ms.terrain = q;
        assert!(!sample.valid());
    }
    for (card, square_ms) in [
        ("a\nb".to_owned(), 0.7),
        ("x".repeat(121), 0.7),
        (String::new(), f64::NAN),
        (String::new(), -1.0),
    ] {
        let sample = Report {
            card,
            square_ms,
            ..report()
        };
        assert!(!sample.valid());
    }
    assert!(report().valid());
}
