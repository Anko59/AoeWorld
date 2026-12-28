//! What still holds an agent without a duty away from the protected classes: patterns, trees and
//! tools whose writes the judge does not know by name.
use crate::agents::{
    context::{Access, Context, Verdict},
    paths,
    shell::Word,
};
use std::{fs, path::Path};

const PATTERN: [char; 6] = ['*', '?', '[', '{', '$', '`'];

/// A path the shell completes: its known directory must not be protected, and what a pattern
/// matches today is judged name by name.
pub(crate) fn pattern(
    context: &Context,
    cwd: Option<&Path>,
    word: &Word,
    access: Access,
) -> Verdict {
    let text = word.text.as_str();
    let cut = text.find(PATTERN).unwrap_or(text.len());
    let start = text[..cut].rfind('/').map_or(0, |slash| slash + 1);
    let known = if start == 0 { "." } else { &text[..start] };
    let Some(directory) = context.resolve(cwd, &Word::literal(known))? else {
        return Ok(());
    };
    if start > 0 {
        context.landing(&directory.join("any"), Access::Put)?;
    }
    if word.computed {
        return Ok(());
    }
    let (component, rest) = match text[start..].split_once('/') {
        Some((component, rest)) => (component, Some(rest)),
        None => (&text[start..], None),
    };
    let head = &component[..component.find(PATTERN).unwrap_or(component.len())];
    let tail = component
        .rfind(['*', '?', ']'])
        .map_or("", |last| &component[last + 1..]);
    for entry in fs::read_dir(&directory).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let hidden = name.starts_with('.') && !head.starts_with('.');
        if hidden || !name.starts_with(head) || !name.ends_with(tail) {
            continue;
        }
        let path = directory.join(&name);
        match rest {
            Some(rest) if path.is_dir() => {
                let mut below = Word::literal(&format!("{}/{rest}", path.display()));
                below.glob = rest.contains(PATTERN);
                context.write(cwd, &below, access)?;
            }
            Some(_) => {}
            None => {
                if let Some(landing) = paths::land(&path) {
                    context.landing(&landing, access)?;
                }
            }
        }
    }
    Ok(())
}

/// Commands that change the paths they are given, refused where those paths are not visible.
pub(crate) fn hidden_writer(inner: &[Word]) -> bool {
    const WRITERS: [&str; 14] = [
        "rm", "rmdir", "unlink", "shred", "mv", "cp", "install", "ln", "tee", "touch", "truncate",
        "chmod", "chown", "gzip",
    ];
    inner.first().is_some_and(|head| {
        let base = head.text.rsplit('/').next().unwrap_or_default();
        WRITERS.contains(&base)
            || base == "sed"
                && inner
                    .iter()
                    .any(|w| w.text.starts_with("-i") || w.text.starts_with("--in-place"))
    })
}

/// A tool the judge knows nothing about may change any file it is given, so it is given no
/// protected one. Scripts are read, not judged: an interpreter is not such a tool.
pub(crate) fn unknown_tool(
    context: &Context,
    cwd: Option<&Path>,
    base: &str,
    rest: &[Word],
) -> Verdict {
    for word in rest {
        let path = match (word.text.starts_with('-'), word.text.split_once('=')) {
            (false, _) => word.clone(),
            (true, Some((_, value))) => word.with_text(value),
            (true, None) => continue,
        };
        context
            .write(cwd, &path, Access::Put)
            .map_err(|reason| format!("`{base}` may change the files it is given: {reason}"))?;
    }
    Ok(())
}
