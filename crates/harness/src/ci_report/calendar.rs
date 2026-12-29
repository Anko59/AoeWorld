//! UTC dates from the `…Z` timestamps GitHub and Git give.
/// `2026-11-25T12:32:38Z` from Unix seconds.
pub(crate) fn iso(seconds: i64) -> String {
    crate::ship::lock::utc(u64::try_from(seconds).unwrap_or(0)).replace(' ', "T")
}

/// The date part of a timestamp: `2026-11-25`.
pub(crate) fn day(at: &str) -> &str {
    at.get(..10).unwrap_or(at)
}
