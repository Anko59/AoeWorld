use super::*;
use crate::process::failed_tests::FailedTests;

/// What `cargo nextest run --failure-output final --success-output never` prints.
const NEXTEST: &str = "\
        PASS [   0.004s] (   1/6715) aoe-map a::fine
        FAIL [   0.074s] (   2/6715) aoe-map terrain::peaks::snow_lies
        PASS [   0.004s] (   3/6715) aoe-map a::fine_too
     Summary [  90.000s] 6715 tests run: 6713 passed, 2 failed, 0 skipped
        FAIL [   0.074s] (   2/6715) aoe-map terrain::peaks::snow_lies
  stdout ───

    running 1 test
    test terrain::peaks::snow_lies ... FAILED

    test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 600 filtered out; finished in 0.07s

  stderr ───

    thread 'terrain::peaks::snow_lies' (76317) panicked at crates/map/src/peaks.rs:107:5:
    assertion `left == right` failed: the crest
      left: 1
     right: 2
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

        FAIL [   0.004s] (   9/6715) aoe-map wire::reads
  stderr ───
    a test prints another run:
            FAIL [   0.1s] aoe-map not_really
    Error: InvalidEnum
 FAIL + LEAK [   0.200s] (  10/6715) aoe-server c::leaks
     TIMEOUT [ 300.012s] (  10/6715) aoe-server c::hung
     SIGABRT [   0.012s] (  11/6715) aoe-server c::aborted
error: test run failed
";

fn read(text: &str, chunk: usize) -> String {
    let mut tests = FailedTests::default();
    for part in text.as_bytes().chunks(chunk) {
        tests.push(part);
    }
    tests.list().unwrap_or_default()
}

#[test]
fn each_failed_test_is_listed_once_with_its_first_line_of_error() {
    let list = read(NEXTEST, 4096);
    assert_eq!(
        list,
        "--- failed tests: 5 ---\n\
         aoe-map terrain::peaks::snow_lies: crates/map/src/peaks.rs:107:5: assertion `left == right` failed: the crest\n\
         aoe-map wire::reads: Error: InvalidEnum\n\
         aoe-server c::aborted (SIGABRT)\n\
         aoe-server c::hung (TIMEOUT)\n\
         aoe-server c::leaks\n"
    );
    assert_eq!(read(NEXTEST, 7), list, "wherever the pipe cuts it");
    assert_eq!(read("        PASS [ 1s] aoe-map a::fine\n", 4096), "");
}

#[test]
fn browser_suites_are_listed_from_their_own_runner() {
    let list = read(include_str!("fixtures/wasm_failure.txt"), 4096);
    assert_eq!(
        list,
        "--- failed tests: 1 ---\n\
         game_renderer::webgl_tests::tiling_pixels::webgl_four_material_junction_has_matching_pixels_on_every_shared_edge: \
         crates/rendering/src/surface_mesh/mix/tests/../../tests/junction.rs:111:5: \
         assertion `left == right` failed: first face covers the edge probe\n"
    );
}

#[test]
fn doctests_are_listed_from_their_own_runner() {
    let text = "test crates/map/src/lib.rs - f (line 3) ... FAILED\n\nfailures:\n\n\
        ---- crates/map/src/lib.rs - f (line 3) stdout ----\n\
        error: expected `;`\n";
    let list = read(text, 4096);
    assert!(
        list.ends_with("---\ncrates/map/src/lib.rs - f (line 3): error: expected `;`\n"),
        "{list}"
    );
}

#[test]
fn a_change_that_breaks_everything_is_cut_and_counted() {
    let text: String = (0..1000)
        .map(|n| format!("        FAIL [   0.1s] aoe-map case_{n:04}\n"))
        .collect();
    let list = read(&text, 4096);
    assert_eq!(list.lines().count(), 302);
    assert!(list.starts_with("--- failed tests: 1000 ---\n"));
    assert!(list.ends_with("(and 700 more)\n"));
    let long = format!("        FAIL [   0.1s] aoe-map {}\n", "x".repeat(100_000));
    assert!(read(&long, 4096).len() < 400);
}

#[test]
fn failures_that_left_the_retained_tail_are_still_known() {
    let root = tempfile::tempdir().unwrap();
    let script = "echo '        FAIL [   0.1s] aoe-map early' >&2; \
        yes filler | head -n 40000 >&2; \
        echo '        FAIL [   0.1s] aoe-map late' >&2; exit 100";
    let captured = capture_in(
        root.path(),
        "sh",
        &["-c", script],
        &[],
        Duration::from_secs(20),
        &Cancellation::default(),
    );
    assert!(captured.truncated);
    assert!(!String::from_utf8_lossy(&captured.stderr).contains("early"));
    assert_eq!(
        captured.failed.list().unwrap(),
        "--- failed tests: 2 ---\naoe-map early\naoe-map late\n"
    );
}
