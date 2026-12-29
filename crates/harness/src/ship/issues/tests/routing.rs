use super::*;

#[test]
fn invalid_destinations_name_the_config_file() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("gates")).unwrap();
    for config in [
        r#"{"dev_ci":0}"#,
        r#"{"dev_ci":1141,"extra":1}"#,
        r#"{"game_review":575,"dev_ci":1141}"#,
    ] {
        std::fs::write(temp.path().join("gates/issues.json"), config).unwrap();
        let error = match Config::load(temp.path()) {
            Ok(_) => panic!("accepted {config}"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("gates/issues.json"));
    }
}
