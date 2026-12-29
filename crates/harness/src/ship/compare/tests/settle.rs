use crate::ship::compare::settle::{Sample, Verdict, decide};

fn sample(at: i64, pending: i64, failed: i64, frame: i64) -> Sample {
    Sample {
        at,
        pending,
        failed,
        frame,
    }
}

#[test]
fn a_quiet_view_that_was_already_drawn_settles_after_one_and_a_half_seconds() {
    // Polled every 250 ms with the frame at 3 from the first poll on.
    let history: Vec<Sample> = (0..=6).map(|i| sample(i * 250, 0, 0, 3)).collect();
    assert_eq!(
        decide(&history),
        Verdict::Settled {
            frame: 3,
            quiet_ms: 1500,
            window_ms: 1500
        }
    );
}

#[test]
fn a_permanently_failing_chunk_fails_the_view_at_twelve_seconds_with_the_count() {
    // The client counts a failed chunk as pending too: pending 2, failed 2 from
    // 250 ms on, the frame quiet. The run starts at 250 ms, so it fails at
    // 12250 ms, not at the 90 s view timeout and not as "not settled".
    let mut history = vec![sample(0, 0, 0, 41)];
    history.extend((1..=49).map(|i| sample(i * 250, 2, 2, 41)));
    assert_eq!(
        decide(&history[..49]),
        Verdict::Unsettled {
            pending: 2,
            failed: 2
        }
    );
    assert_eq!(decide(&history), Verdict::Failed { failed: 2 });
}

#[test]
fn missing_or_unpresented_frames_are_not_settled_even_with_zero_pending() {
    for frame in [-1, 0] {
        let history = [sample(0, 0, 0, frame), sample(5000, 0, 0, frame)];
        assert!(
            matches!(decide(&history), Verdict::Unsettled { .. }),
            "{frame}"
        );
    }
}
