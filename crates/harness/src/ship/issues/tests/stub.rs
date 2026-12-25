//! A stubbed `gh` first on PATH and a checkout whose origin is
//! github.com/project/checkout, under the issue tests' environment lock.
use super::tests::ENVIRONMENT;
use std::{
    ffi::OsString, fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command,
    sync::MutexGuard,
};

const GH: &str = r#"#!/bin/sh
printf -- '---\n' >> "$GH_LOG"
printf '<%s>\n' "$@" >> "$GH_LOG"
if [ "${GH_FAIL_NUMBER-}" = "$3" ] && [ "$2" = view ]; then echo "stub failure" >&2; exit 1; fi
for arg in "$@"; do
  if [ -n "${GH_FAIL-}" ] && [ "$arg" = "$GH_FAIL" ]; then
    # A failing gh has still read its piped body: drain it before exiting.
    case " $* " in *" --body-file - "*) cat > /dev/null ;; esac
    echo "stub failure" >&2; exit 1
  fi
done
case "$1" in
  --version) printf 'gh version 2.100.0\n' ;;
  api) case "$*" in
    *'/actions/workflows?per_page=100&page=1')
      if [ -n "${GH_WORKFLOWS-}" ]; then printf '%s' "$GH_WORKFLOWS"; else printf '{"total_count":0,"workflows":[]}'; fi ;;
    *'/actions/workflows/dev-checks.yml/runs?'*)
      if [ -n "${GH_CHECKS_JSON-}" ]; then printf '%s' "$GH_CHECKS_JSON"; else printf '{"workflow_runs":[]}'; fi ;;
    *'/actions/workflows/ci.yml/runs?'*|*'/actions/workflows/'*'/runs?status=completed&per_page=5')
      if [ -n "${GH_RUNS_JSON-}" ]; then printf '%s' "$GH_RUNS_JSON"; else printf '{"workflow_runs":[]}'; fi ;;
    */compare/*)
      case "$*" in
        *'per_page=1&page=1'*) printf '%s' "${GH_COMPARE_FIRST:-${GH_COMPARE_JSON-}}" ;;
        *'per_page=100&page=2'*) printf '%s' "${GH_COMPARE_P2:-${GH_COMPARE_JSON-}}" ;;
        *'per_page=100&page=3'*) printf '%s' "${GH_COMPARE_P3:-${GH_COMPARE_JSON-}}" ;;
        *) printf '%s' "${GH_COMPARE_P1:-${GH_COMPARE_JSON-}}" ;;
      esac ;;
    *'/actions/runs/'*'/jobs'*) printf '%s' "${GH_JOBS_JSON-}" ;;
    *'/actions/jobs/'*'/logs'*)
      # Like the real gh: a log with colours is printed only when the caller asks for it.
      case " $* ${GH_JOB_LOG-}" in
        *' --allow-escape-sequences '*) ;;
        *"$(printf '\033')"*) echo 'the response contains terminal escape sequences; pass --allow-escape-sequences to output it anyway' >&2; exit 1 ;;
      esac
      printf '%s' "${GH_JOB_LOG-}" ;;
    *graphql*) request=$(cat)
      if [ -n "${GH_TRACE_PLACEMENT-}" ]; then printf '%s\n' "$request" >> "$GH_LOG"; fi
      case "$request" in
        *updateIssueIssueType*) if [ -n "${GH_FAIL_TYPE-}" ]; then exit 1; fi ;;
        *'issue(number: $number)'*) if [ -n "${GH_PLACED-}" ]; then printf '%s' "$GH_PLACED"; exit 0; fi ;;
      esac
      printf '%s' '{"data":{"repository":{"id":"R","issueTypes":{"nodes":[{"id":"T","name":"Task"},{"id":"B","name":"Bug"}]},"issueFields":{"nodes":[{"id":"F","name":"Area","options":[{"id":"O","name":"harness"},{"id":"O2","name":"simulation"},{"id":"O3","name":"ci"}]},{"id":"F2","name":"Source","options":[{"id":"S1","name":"review-finding"},{"id":"S2","name":"nightly"},{"id":"S3","name":"agent"}]},{"id":"F3","name":"Priority","options":[{"id":"P2","name":"P2"}]}]},"planningStatuses":{"nodes":[{"id":"S","name":"Backlog"}]},"issue":{"id":"I","status":null},"parent":{"id":"P","issueType":{"name":"Goal"}}}}}' ;;
    *) printf '%s' "$GH_LIST_JSON" ;;
  esac ;;
  issue|pr) case "$2" in
    create|edit)
      cat >> "$GH_BODY_LOG"; printf -- '\n===\n' >> "$GH_BODY_LOG"
      if [ "$2" = create ]; then printf 'https://github.com/project/checkout/issues/99\n'; fi ;;
    view)
      if [ -n "${GH_VIEW_RESPONSES-}" ]; then
        count=$(cat "$GH_VIEW_RESPONSES/count")
        count=$((count + 1))
        printf '%s' "$count" > "$GH_VIEW_RESPONSES/count"
        cat "$GH_VIEW_RESPONSES/$count"
      else
        case " $* " in
          *" state "*|*" state,body "*) printf '%s' "$GH_VIEW_JSON" ;;
          *" state,body,updatedAt "*) printf '%s' "$GH_VIEW_JSON" ;;
          *" body,updatedAt "*) printf '%s' "$GH_VIEW_JSON" ;;
          *" updatedAt "*) printf '2026-10-14T00:00:00Z' ;;
          *) printf '%s' "${GH_VIEW_BODY-}" ;;
        esac
      fi ;;
    # Like the real gh, read a body piped on stdin (`--body-file -`) to its
    # end: exiting first closes the pipe under the writer (EPIPE).
    *) case " $* " in *" --body-file - "*) cat >> "$GH_BODY_LOG"; printf -- '\n===\n' >> "$GH_BODY_LOG" ;; esac ;;
  esac ;;
  pr) if [ "$2" = list ]; then printf '%s' "${GH_OPEN_PR-}"; fi
    # Like GitHub for `pr view --json isDraft,autoMergeRequest`: a ready PR, nothing armed.
    if [ "$2" = view ]; then printf '{"isDraft":false,"autoMergeRequest":null}\n'; fi
    case " $* " in *" --body-file - "*) cat >> "$GH_BODY_LOG"; printf -- '\n===\n' >> "$GH_BODY_LOG" ;; esac ;;
esac
"#;

pub(super) struct Stub {
    _guard: MutexGuard<'static, ()>,
    _temp: tempfile::TempDir,
    pub(super) root: PathBuf,
    log: PathBuf,
    bodies: PathBuf,
    saved: Vec<(&'static str, Option<OsString>)>,
}

impl Stub {
    /// `listing` is what `gh api` prints for the open issues.
    pub(super) fn new(listing: &serde_json::Value) -> Self {
        let guard = ENVIRONMENT.lock().unwrap_or_else(|e| e.into_inner());
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("checkout");
        fs::create_dir_all(root.join("gates")).unwrap();
        fs::copy(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../gates/issues.json"),
            root.join("gates/issues.json"),
        )
        .unwrap();
        fs::copy(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../gates/registry.json"),
            root.join("gates/registry.json"),
        )
        .unwrap();
        for args in [
            &["init", "-q"][..],
            &[
                "remote",
                "add",
                "origin",
                "https://github.com/project/checkout.git",
            ],
        ] {
            assert!(
                Command::new("git")
                    .args(args)
                    .current_dir(&root)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let bin = temp.path().join("bin");
        fs::create_dir(&bin).unwrap();
        fs::write(bin.join("gh"), GH).unwrap();
        fs::set_permissions(bin.join("gh"), fs::Permissions::from_mode(0o755)).unwrap();
        let log = temp.path().join("gh.log");
        let bodies = temp.path().join("bodies.log");
        fs::write(&log, "").unwrap();
        fs::write(&bodies, "").unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut stub = Self {
            _guard: guard,
            _temp: temp,
            root,
            log,
            bodies,
            saved: Vec::new(),
        };
        stub.set(
            "PATH",
            &format!("{}:{}", bin.display(), path.to_string_lossy()),
        );
        stub.set("GH_LOG", &stub.log.display().to_string());
        stub.set("GH_BODY_LOG", &stub.bodies.display().to_string());
        stub.set("GH_LIST_JSON", &listing.to_string());
        stub.set("GITHUB_REPOSITORY", "wrong/override");
        stub.set("GH_REPO", "wrong/override");
        stub.unset("GH_FAIL");
        stub.unset("GH_TRACE_PLACEMENT");
        stub.unset("GH_FAIL_TYPE");
        stub.unset("GH_PLACED");
        stub.unset("GH_FAIL_NUMBER");
        stub.unset("GH_VIEW_BODY");
        stub.unset("GH_VIEW_RESPONSES");
        stub.unset("GH_OPEN_PR");
        stub.unset("GH_JOBS_JSON");
        stub.unset("GH_JOB_LOG");
        stub.unset("GH_RUNS_JSON");
        stub.unset("GH_CHECKS_JSON");
        stub.unset("GH_WORKFLOWS");
        stub.unset("GH_COMPARE_JSON");
        for name in [
            "GH_COMPARE_FIRST",
            "GH_COMPARE_P1",
            "GH_COMPARE_P2",
            "GH_COMPARE_P3",
        ] {
            stub.unset(name);
        }
        stub.set(
            "GH_VIEW_JSON",
            r#####"{"state":"OPEN","body":"#### Game findings (owned by the game session)\n","updatedAt":"2026-10-14T00:00:00Z"}"#####,
        );
        stub.unset("AOE_AGENT_ROLE");
        stub
    }

    pub(super) fn set(&mut self, name: &'static str, value: &str) {
        if name == "GH_VIEW_BODY" {
            self.set(
                "GH_VIEW_JSON",
                &serde_json::json!({
                    "state": "OPEN", "body": value, "updatedAt": "2026-10-14T00:00:00Z"
                })
                .to_string(),
            );
        }
        self.saved.push((name, std::env::var_os(name)));
        unsafe { std::env::set_var(name, value) };
    }

    pub(super) fn unset(&mut self, name: &'static str) {
        self.saved.push((name, std::env::var_os(name)));
        unsafe { std::env::remove_var(name) };
    }

    /// Every `gh` call so far, one `<arg>` per line, calls split by `---`.
    pub(super) fn calls(&self) -> String {
        fs::read_to_string(&self.log).unwrap()
    }

    /// The bodies `gh issue create` read on standard input, split by `===`.
    pub(super) fn bodies(&self) -> String {
        fs::read_to_string(&self.bodies).unwrap()
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        for (name, value) in self.saved.drain(..).rev() {
            match value {
                Some(value) => unsafe { std::env::set_var(name, value) },
                None => unsafe { std::env::remove_var(name) },
            }
        }
    }
}
