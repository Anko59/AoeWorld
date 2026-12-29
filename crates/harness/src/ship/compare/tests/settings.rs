use crate::ship::compare::{
    config::{self, Config},
    server,
};
use std::path::Path;

fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |name| {
        pairs
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| (*v).to_owned())
    }
}

#[test]
fn running_apps_must_be_plain_loopback_urls_and_numbers_bounded() {
    let root = Path::new("/work/repo");
    for bad in [
        "http://example.com:80/",
        "https://127.0.0.1:8080/",
        "http://127.0.0.1/",
        "http://u:p@127.0.0.1:80/",
        "http://127.0.0.1:8080/x",
        "http://127.0.0.1:8080/?a=1",
        "nonsense",
    ] {
        assert!(
            Config::from_env(root, &env(&[("COMPARE_BEFORE", bad)])).is_err(),
            "{bad}"
        );
    }
    assert_eq!(
        server::running_url("X", "http://localhost:81").expect("ok"),
        "http://localhost:81/"
    );
    for bad in ["0", "9", "601", "x", "-1"] {
        assert!(
            Config::from_env(root, &env(&[("COMPARE_VIEW_TIMEOUT_SECONDS", bad)])).is_err(),
            "{bad}"
        );
    }
    assert!(Config::from_env(root, &env(&[("COMPARE_BUDGET_MINUTES", "241")])).is_err());
}

#[test]
fn the_output_stays_below_the_cache_directory() {
    let root = Path::new("/work/repo");
    assert!(config::output_directory(root, Path::new(".cache/compare/x")).is_ok());
    for bad in ["x", ".cache", ".cache/../etc", "/tmp/out", "../.cache/x"] {
        assert!(
            config::output_directory(root, Path::new(bad)).is_err(),
            "{bad}"
        );
    }
    assert_eq!(
        config::branch_directory("harness/make-compare"),
        "harness-make-compare"
    );
    assert_eq!(config::branch_directory("HEAD"), "HEAD");
    assert_eq!(config::branch_directory(".."), "detached");
}
