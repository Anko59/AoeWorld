//! What the Mac forwards into the VM: the runtime's own markers reach `make
//! ship`, so the merge commit's trailers name the session and the runtime
//! (docs/post-push.md#delivery-data); a token never does.
use super::mac::Mac;

#[test]
fn the_runtime_markers_reach_the_vm_and_a_token_never_does() {
    let mac = Mac::new();
    let before = mac.read("vm");
    let mut command = mac.launch(&["exec", "ship"]);
    let status = command
        .env("AOE_NATIVE_SHIP", "")
        .env("CLAUDECODE", "1")
        .env("CLAUDE_CODE_SESSION_ID", "f119943d-session")
        .env("CODEX_THREAD_ID", "thread-7")
        .env("PI_CODING_AGENT", "1")
        .env("GH_TOKEN", "never-forwarded")
        .env("CLAUDE_CODE_OAUTH_TOKEN", "never-forwarded")
        .status()
        .unwrap();
    assert!(status.success());
    let sent = mac.read("vm")[before.len()..].to_owned();
    for marker in [
        "'CLAUDECODE=1'",
        "'CLAUDE_CODE_SESSION_ID=f119943d-session'",
        "'CODEX_THREAD_ID=thread-7'",
        "'PI_CODING_AGENT=1'",
    ] {
        assert!(sent.contains(marker), "{marker} in {sent}");
    }
    assert!(!sent.contains("never-forwarded"), "{sent}");
}
