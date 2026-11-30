//! Two writers, one comment. Each writer reads the comment, composes its own version from what it
//! read and writes it; when the two do that within a second or two of each other, the later write
//! puts a placeholder ("is still running") over the part the other writer had just written, and
//! nothing would ever correct it. So after its write a writer waits a few seconds, longer than a
//! read followed by a write takes, reads the comment again and, when its own part is no longer in
//! it, composes once more from what it now reads and writes again. The first write stands
//! whatever happens here: a failed second read is no error.
use std::time::Duration;

type Result<T> = std::result::Result<T, String>;

/// What a comment holds: its id and its body.
pub(super) type Comment = (u64, String);

/// How long a writer waits before it reads again (`AOE_COMMENT_SETTLE_MS` names another, for tests).
pub(super) fn wait() -> Duration {
    let millis = std::env::var("AOE_COMMENT_SETTLE_MS")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(5_000);
    Duration::from_millis(millis)
}

/// Writes `compose(what is read)`, then, after `wait`, once more when the comment no longer holds
/// the writer's own part (`own` says it does). Returns how many times it wrote: one or two.
pub(super) fn write_twice(
    read: &mut dyn FnMut() -> Result<Option<Comment>>,
    write: &mut dyn FnMut(Option<u64>, &str) -> Result<()>,
    compose: &dyn Fn(Option<&str>) -> String,
    own: &dyn Fn(&str) -> bool,
    wait: Duration,
) -> Result<usize> {
    let first = read()?;
    let body = compose(first.as_ref().map(|(_, body)| body.as_str()));
    write(first.as_ref().map(|(id, _)| *id), &body)?;
    std::thread::sleep(wait);
    match read() {
        Ok(Some((id, now))) if !own(&now) => {
            write(Some(id), &compose(Some(&now)))?;
            Ok(2)
        }
        _ => Ok(1),
    }
}
