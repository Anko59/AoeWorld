use super::*;

#[test]
fn each_reset_starts_the_family_again_and_keeps_both_ends_of_each_scale() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    tournament(root);
    let series = |day: u8, id: &str, rating: u32| {
        (0..100)
            .map(|i| {
                json!({
                    "time":format!("2026-12-{day}T{:02}:{:02}:00Z",i/60,i%60),
                    "id":id,"rating":rating+i,"error":2,"games":5+i,
                    "author":"secret"
                })
            })
            .collect::<Vec<_>>()
    };
    let mut opening = series(19, "child", 2200);
    opening.extend(series(19, "unlisted", 9999));
    let old = json!({"opening":opening,"fitness":series(20,"strong",1800),"regraded":series(21,"child",1400)});
    fs::write(root.join("chapters.json"), old.to_string()).unwrap();
    let all = results(root);
    let public = serde_json::to_string(&all).unwrap();
    assert!(!public.contains("secret") && !public.contains("unlisted"));
    assert_eq!(
        all.resets.iter().map(|r| r.1).collect::<Vec<_>>(),
        ["Fitness", "Regraded", "Kings"]
    );
    let family = all.families.iter().find(|f| f.name == "raiders").unwrap();
    let values: Vec<_> = family.curve.iter().map(|p| p.1 as u32).collect();
    for end in [2200, 2299, 1800, 1899, 1400, 1499, 1200] {
        assert!(values.contains(&end));
    }
    assert_eq!(values.len(), 181);
}
