use super::calendar;

#[test]
fn utc_calendar_helpers() {
    assert_eq!(calendar::iso(1_795_609_958), "2026-11-25T12:32:38Z");
    assert_eq!(calendar::day("2026-11-25T12:32:38Z"), "2026-11-25");
}
