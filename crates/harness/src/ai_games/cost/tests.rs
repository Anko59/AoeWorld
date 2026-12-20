use super::*;
use std::path::PathBuf;

#[derive(Debug)]
struct Busy;

impl aoe_ai::Candidate for Busy {
    fn name(&self) -> &'static str {
        "busy"
    }
    fn landing(&self, ctx: &mut aoe_ai::context::Context<'_>) -> aoe_ai::candidate::Decision {
        let mut n = 1u64;
        for _ in 0..10_000 {
            n = std::hint::black_box(n.wrapping_mul(17));
        }
        aoe_ai::Candidate::landing(&aoe_ai::Reference, ctx)
    }
}

async fn fixture(dir: &Path) -> PathBuf {
    let path = dir.join("test.bin");
    save(dir, &path, 128, None, 4).await.unwrap();
    path
}

#[tokio::test]
async fn saved_inputs_replay_exactly_four_decisions() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = fs::read(fixture(dir.path()).await).unwrap();
    for _ in 0..2 {
        let mut switches = 0;
        assert_eq!(
            HeadlessMatch::replay_probe(&bytes, Config::default(), || switches += 1).unwrap(),
            4
        );
        assert_eq!(switches, 16);
    }
    assert!(
        HeadlessMatch::replay_probe(&bytes[..bytes.len() - 1], Config::default(), || {}).is_err()
    );
}

#[tokio::test]
#[ignore = "make ai-cost-test uses the analysis image"]
async fn private_work() {
    if let Some(path) = std::env::var_os("PROBE_TEST_FILE") {
        let mut config = Config::default();
        if std::env::var_os("PROBE_BUSY").is_some() {
            config.strategy = &Busy;
        }
        replay(Path::new(&path), config, DECISIONS).unwrap();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("opening.bin");
    save(dir.path(), &path, 128, None, DECISIONS).await.unwrap();
    let count = |busy| {
        let mut cmd = callgrind(&dir.path().join("profile")).unwrap();
        cmd.args([
            "--ignored",
            "--exact",
            "ai_games::cost::tests::private_work",
        ])
        .env("PROBE_TEST_FILE", &path);
        if busy {
            cmd.env("PROBE_BUSY", "1");
        }
        measure(cmd, &dir.path().join("profile")).unwrap()
    };
    let a = count(false);
    let b = count(false);
    let c = count(true);
    println!("Ir: {a} {b} {c}");
    assert_eq!(a, b);
    assert!(c > a);
}
