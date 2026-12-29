use super::*;

#[test]
fn browser_content_rejects_truncated_extra_and_invalid_records() {
    let data = browser_content();
    for end in 0..data.len() {
        assert!(
            BrowserContent::decode(&data[..end]).is_err(),
            "prefix {end}"
        );
    }
    let mut extra = data.clone();
    extra.push(0);
    assert!(BrowserContent::decode(&extra).is_err());
    for index in [0, 1, 2, 3, 4] {
        let mut bad = data.clone();
        bad[index] = -1;
        assert!(BrowserContent::decode(&bad).is_err(), "header {index}");
    }
    for index in [9, 10] {
        let mut bad = data.clone();
        bad[index] = 1_000_000;
        assert!(
            BrowserContent::decode(&bad).is_err(),
            "unbounded footprint {index}"
        );
    }
}
