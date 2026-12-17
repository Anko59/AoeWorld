use super::helpers::{valid_path, valid_pattern};

/// * and ? stay within a segment. A whole ** matches zero or more segments.
pub(crate) fn glob(pattern: &str, path: &str) -> bool {
    let Some((prefix, _)) = pattern.split_once(['*', '?']) else {
        return pattern == path && valid_pattern(pattern);
    };
    // A trailing /** can match the directory itself, without the slash.
    if !path.starts_with(prefix.trim_end_matches('/'))
        || !valid_pattern(pattern)
        || !valid_path(path)
    {
        return false;
    }
    let parts: Vec<_> = path.split('/').collect();
    matches(pattern.split('/'), &parts, "**", segment_glob)
}

fn segment_glob(pattern: &str, text: &str) -> bool {
    if !pattern.contains(['*', '?']) {
        return pattern == text;
    }
    let chars: Vec<_> = text.chars().collect();
    matches(pattern.chars(), &chars, '*', |p, c| p == '?' || p == c)
}

/// row[i] means the pattern so far matches the first i items. A star extends
/// matches forward. A single item reads the previous row, so update backwards.
fn matches<T: Copy + Eq>(
    pattern: impl Iterator<Item = T>,
    items: &[T],
    star: T,
    one: impl Fn(T, T) -> bool,
) -> bool {
    let mut row = vec![false; items.len() + 1];
    row[0] = true;
    for token in pattern {
        if token == star {
            for i in 0..items.len() {
                row[i + 1] = row[i + 1] || row[i];
            }
        } else {
            for i in (0..items.len()).rev() {
                row[i + 1] = row[i] && one(token, items[i]);
            }
            row[0] = false;
        }
    }
    row[items.len()]
}
