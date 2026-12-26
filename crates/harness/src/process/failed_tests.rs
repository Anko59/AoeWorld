//! Every failed test of a command with its first line of error, read while the output passes:
//! the retained tail of a long run holds only the last few.
use std::collections::BTreeMap;

/// Tests named in the list; a change that breaks everything is only counted beyond it.
const LISTED: usize = 300;
const LINE_CHARS: usize = 300;
/// Bytes read of one output line; the rest of it is skipped.
const LINE_BYTES: usize = 4096;

#[derive(Clone, Debug, Default)]
pub(crate) struct FailedTests {
    /// Error lines by test name, empty until one is seen.
    errors: BTreeMap<String, String>,
    /// The test whose output is being read.
    current: Option<String>,
    /// Where it panicked, until the message on the next line.
    panicked: Option<String>,
    line: Vec<u8>,
}

impl FailedTests {
    pub(super) fn push(&mut self, chunk: &[u8]) {
        for part in chunk.split_inclusive(|byte| *byte == b'\n') {
            let room = LINE_BYTES.saturating_sub(self.line.len());
            self.line.extend(&part[..part.len().min(room)]);
            if part.ends_with(b"\n") {
                self.end_line();
            }
        }
    }

    fn end_line(&mut self) {
        let bytes = std::mem::take(&mut self.line);
        let line = String::from_utf8_lossy(&bytes);
        let line = line.trim_end();
        if let Some(name) = failed_name(line) {
            self.errors.entry(name.clone()).or_default();
            self.current = Some(name);
            self.panicked = None;
            return;
        }
        // The runner's own last word, not the output of a test.
        if line == "error: test run failed" {
            self.current = None;
            return;
        }
        let text = line.trim_start();
        let error = if let Some(place) = self.panicked.take() {
            format!("{place} {text}")
        } else if let Some((_, place)) = text.split_once("panicked at ") {
            self.panicked = Some(place.to_owned());
            return;
        } else if text.starts_with("Error: ") || text.starts_with("error: ") {
            text.to_owned()
        } else {
            return;
        };
        let known = self
            .current
            .as_ref()
            .and_then(|name| self.errors.get_mut(name));
        if let Some(known) = known.filter(|known| known.is_empty()) {
            *known = error;
        }
    }

    pub(super) fn merge(mut self, other: Self) -> Self {
        for (name, error) in other.errors {
            let known = self.errors.entry(name).or_default();
            if known.is_empty() {
                *known = error;
            }
        }
        self
    }

    /// One line for each failed test, sorted by crate and module, or `None` without any.
    pub(super) fn list(&self) -> Option<String> {
        let total = self.errors.len();
        if total == 0 {
            return None;
        }
        let mut out = format!("--- failed tests: {total} ---\n");
        for (name, error) in self.errors.iter().take(LISTED) {
            let line = match error.as_str() {
                "" => name.clone(),
                error => format!("{name}: {error}"),
            };
            out.extend(line.chars().take(LINE_CHARS));
            if line.chars().count() > LINE_CHARS {
                out.push('…');
            }
            out.push('\n');
        }
        if total > LISTED {
            out.push_str(&format!("(and {} more)\n", total - LISTED));
        }
        Some(out)
    }
}

/// The test a runner's own line reports as failed: nextest `FAIL [..] (n/m) crate test`, also
/// `TIMEOUT` and a signal, or libtest `test name ... FAILED` and the `---- name stdout ----`
/// above its output. libtest lines inside nextest's output are indented and name no crate.
fn failed_name(line: &str) -> Option<String> {
    if let Some(test) = line
        .strip_prefix("test ")
        .and_then(|rest| rest.strip_suffix(" ... FAILED"))
        .or_else(|| {
            line.strip_prefix("---- ")
                .and_then(|rest| rest.strip_suffix(" stdout ----"))
        })
    {
        return Some(test.to_owned());
    }
    let (status, rest) = line.trim_start().split_once(" [")?;
    let failed = ["FAIL", "TIMEOUT", "ABORT"].contains(&status)
        || (status.starts_with("SIG") && status.bytes().all(|b| b.is_ascii_alphanumeric()));
    let (_, name) = rest.split_once(']').filter(|_| failed)?;
    let name = name.trim_start();
    let name = match name.strip_prefix('(').and_then(|n| n.split_once(')')) {
        Some((_, name)) => name.trim_start(),
        None => name,
    };
    let known = if status == "FAIL" {
        name.to_owned()
    } else {
        format!("{name} ({status})")
    };
    (!name.is_empty()).then_some(known)
}
