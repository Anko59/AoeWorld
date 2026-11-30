//! Two writers, one comment. Each writer reads the comment, composes its own version from what it
//! read and writes it; when the two do that within a second or two of each other, the later write
//! puts a placeholder ("is still running") over the part the other writer had just written, and
//! nothing would ever correct it. Worse, when there is no comment yet both create one. So after its
//! write a writer waits a few seconds, longer than a read followed by a write takes, reads the
//! comments again and
//! - when it created a comment and an older one of the workflow exists, deletes its own: the older
//!   one is the comment;
//! - when its own part is no longer in the comment, composes once more from what it now reads and
//!   writes again.
//!
//! The first write stands whatever happens here: a failed second read is no error.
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

/// Writes a body into the comment `id` (a new one without) and says which comment it wrote, when
/// it knows.
type Write<'a> = dyn FnMut(Option<u64>, &str) -> Result<Option<u64>> + 'a;

/// The three things a writer does to the comments of a pull request.
pub(super) struct Comments<'a> {
    /// The workflow's own comments, oldest first.
    pub read: &'a mut dyn FnMut() -> Result<Vec<Comment>>,
    pub write: &'a mut Write<'a>,
    pub delete: &'a mut dyn FnMut(u64) -> Result<()>,
}

/// Writes `compose(what is read)`, then, after `wait`, settles what the two writers did to each
/// other (above). Returns how many times it wrote: one or two.
pub(super) fn write_twice(
    comments: Comments<'_>,
    compose: &dyn Fn(Option<&str>) -> String,
    own: &dyn Fn(&str) -> bool,
    wait: Duration,
) -> Result<usize> {
    let Comments {
        read,
        write,
        delete,
    } = comments;
    let first = read()?;
    let target = first.first().map(|(id, _)| *id);
    let body = compose(first.first().map(|(_, body)| body.as_str()));
    let written = write(target, &body)?;
    std::thread::sleep(wait);
    let Ok(now) = read() else {
        return Ok(1);
    };
    // A comment this writer created while another one existed, or appeared: the older one stays.
    let mine = written.filter(|_| target.is_none());
    let mut keep = now.first();
    if let (Some(mine), Some(oldest)) = (mine, now.first())
        && oldest.0 != mine
        && now.iter().any(|(id, _)| *id == mine)
    {
        let _ = delete(mine);
        keep = Some(oldest);
    }
    match keep {
        Some((id, body)) if !own(body) => {
            write(Some(*id), &compose(Some(body)))?;
            Ok(2)
        }
        _ => Ok(1),
    }
}
