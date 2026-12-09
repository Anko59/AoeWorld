//! Where the tester's tests go: the prompt lists the existing test modules and helpers of the
//! production code a task touches, and a test file the tester adds must sit in such a module.
use crate::ship::git;
use std::{collections::BTreeSet, fs, path::Path};

#[cfg(test)]
mod tests;

/// Paths a task or plan names that exist in the checkout (files or directories).
fn named_paths(root: &Path, task: &str) -> Vec<String> {
    let mut found = BTreeSet::new();
    for word in task.split(|c: char| c.is_whitespace() || "`'\"()[]<>,;".contains(c)) {
        let word = word.trim_end_matches(['.', ':']).trim_start_matches("./");
        let rooted = ["crates/", "browser/", "web/", "tools/"]
            .iter()
            .any(|p| word.starts_with(p));
        if rooted && !word.contains("..") && root.join(word).exists() {
            found.insert(word.trim_end_matches('/').to_owned());
        }
    }
    found.into_iter().collect()
}

/// The existing test modules beside the production path `path` (a file or a directory).
pub(super) fn test_modules(root: &Path, path: &str) -> Vec<String> {
    let p = Path::new(path);
    let mut dirs = Vec::new();
    let mut names = Vec::new();
    if root.join(p).is_dir() {
        dirs.push(p.to_path_buf());
    } else if let Some(parent) = p.parent() {
        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
            if !matches!(stem, "mod" | "lib" | "main") {
                dirs.push(parent.join(stem));
                names.push(parent.join(format!("{stem}_tests.rs")));
            }
        }
        dirs.push(parent.to_path_buf());
    }
    let mut out = Vec::new();
    for dir in dirs {
        for candidate in [dir.join("tests.rs"), dir.join("tests")] {
            if root.join(&candidate).exists() {
                out.push(candidate.to_string_lossy().into_owned());
            }
        }
    }
    out.extend(
        names
            .into_iter()
            .filter(|n| root.join(n).exists())
            .map(|n| n.to_string_lossy().into_owned()),
    );
    out.dedup();
    out
}

fn files_of(root: &Path, module: &str) -> Vec<String> {
    let path = root.join(module);
    if path.is_file() {
        return vec![module.to_owned()];
    }
    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(&path) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_file() {
                files.push(format!("{module}/{name}"));
            }
        }
    }
    files.sort();
    files
}

/// The helper imports and helper modules the test files of `modules` already use.
pub(super) fn helpers(root: &Path, modules: &[String]) -> Vec<String> {
    const WORDS: [&str; 7] = [
        "fixture", "helper", "builder", "support", "world", "common", "harness",
    ];
    let mut found = BTreeSet::new();
    for file in modules.iter().flat_map(|m| files_of(root, m)).take(40) {
        let lower = file.to_ascii_lowercase();
        if WORDS
            .iter()
            .any(|w| lower.rsplit('/').next().is_some_and(|f| f.contains(w)))
        {
            found.insert(format!("helper module `{file}`"));
        }
        let Ok(text) = fs::read_to_string(root.join(&file)) else {
            continue;
        };
        for line in text.lines().map(str::trim) {
            let import = line.starts_with("use ") || line.starts_with("import ");
            let local =
                line.starts_with("use ") || line.contains("from '.") || line.contains("from \".");
            let lower = line.to_ascii_lowercase();
            if import && local && WORDS.iter().any(|w| lower.contains(w)) {
                found.insert(format!("`{line}` (in `{file}`)"));
            }
        }
    }
    found.into_iter().take(20).collect()
}

/// The prompt section that tells the tester where tests go and what to reuse.
pub(super) fn guide(root: &Path, task: &str) -> String {
    let mut modules = Vec::new();
    for path in named_paths(root, task) {
        for module in test_modules(root, &path) {
            if !modules.contains(&module) {
                modules.push(module);
            }
        }
    }
    let mut out = String::from("Test placement (the driver refuses tests elsewhere):\n");
    if modules.is_empty() {
        out.push_str("- The task names no production path with a test module: find the nearest existing `tests.rs`, `tests/` or `*_tests.rs` of the module you test, or the existing browser spec directory, and add there.\n");
    } else {
        out.push_str("- Existing test modules of the code this task touches:\n");
        for module in &modules {
            out.push_str(&format!("  - `{module}`\n"));
        }
    }
    let helpers = helpers(root, &modules);
    if !helpers.is_empty() {
        out.push_str("- Shared fixtures, builders and helpers those tests already use:\n");
        for helper in &helpers {
            out.push_str(&format!("  - {helper}\n"));
        }
    }
    out.push_str("- Add tests to those existing modules and build worlds with those helpers. Add a helper only when none fits, and then in the existing helper module. If the module has no test module, say so in your report and use the nearest existing one. A new test file goes in an existing `tests/` directory (declared in its `mod.rs`) or an existing browser spec directory; never a new top-level test directory.\n");
    out
}

/// Whether `file` declares the module `name` (`mod name`, or a `#[path]` to `name.rs`).
fn declares(root: &Path, file: &Path, name: &str) -> bool {
    let Ok(text) = fs::read_to_string(root.join(file)) else {
        return false;
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("//"))
        .any(|line| {
            let after = line.split_once("mod ").map(|(_, rest)| rest);
            after.is_some_and(|rest| {
                rest.trim_start_matches(|c: char| c == ' ')
                    .strip_prefix(name)
                    .is_some_and(|tail| tail.starts_with([';', ' ', '{']))
            }) || line.contains(&format!("/{name}.rs\""))
        })
}

fn expected(path: &Path) -> String {
    let parent = path.parent().unwrap_or(Path::new(""));
    format!(
        "an existing test module: `{0}/tests.rs`, a file in an existing `{0}/tests/` directory declared by its `mod.rs`, or `{0}/*_tests.rs`",
        parent.display()
    )
}

/// Why the added test file `path` is in the wrong place, if it is. `tracked` holds the
/// repository paths at the round's start.
pub(super) fn refusal(root: &Path, tracked: &BTreeSet<String>, path: &str) -> Option<String> {
    let p = Path::new(path);
    let dir = p.parent()?;
    let dir_text = dir.to_string_lossy();
    let under = |d: &str| tracked.iter().any(|t| t.starts_with(&format!("{d}/")));
    let wrong = |what: &str| Some(format!("{path}: {what}; put it in {}", expected(p)));
    if path.ends_with(".spec.ts") || path.ends_with(".test.ts") {
        let area = tracked.iter().any(|t| {
            t.starts_with(&format!("{dir_text}/"))
                && (t.ends_with(".spec.ts") || t.ends_with(".test.ts"))
        });
        return (!area).then(|| format!("{path}: no browser spec area exists at `{dir_text}`; put the spec in a directory that already holds specs (for example beside the specs of the feature under `browser/tests/`)"));
    }
    if !path.ends_with(".rs") {
        // Data fixtures: the directory must already exist.
        return (!under(&dir_text)).then(|| format!("{path}: `{dir_text}` is a new directory; put the fixture beside the existing ones of the test module"));
    }
    // Fuzz targets are Cargo binaries, found without a declaration.
    if path.starts_with("fuzz/") {
        return None;
    }
    let stem = p.file_stem()?.to_str()?;
    // Cargo discovers `<crate>/tests/<file>.rs` (the crate's integration tests) without a declaration.
    if dir.file_name().is_some_and(|n| n == "tests")
        && root.join(dir.parent()?).join("Cargo.toml").exists()
    {
        return None;
    }
    // The nearest existing ancestor must hold tests or be a test directory.
    let mut ancestor = dir;
    while !under(&ancestor.to_string_lossy()) {
        ancestor = ancestor.parent()?;
        if ancestor.as_os_str().is_empty() {
            return wrong("no existing test module holds this directory");
        }
    }
    let ancestor_text = ancestor.to_string_lossy();
    let in_tests = ancestor_text.split('/').any(|c| c == "tests");
    if ancestor != dir && !in_tests {
        return wrong("it creates a new test directory outside any existing test module");
    }
    // The module that declares it: `mod.rs` of the directory, or the `<dir>.rs` beside it, or
    // for a file next to production code, that code's own file. A new `mod.rs` is declared
    // one level up.
    let (name, holder) = if stem == "mod" {
        (dir.file_name()?.to_str()?, dir.parent()?)
    } else {
        (stem, dir)
    };
    let declarers = [
        holder.join("mod.rs"),
        holder.with_extension("rs"),
        holder.join("lib.rs"),
        holder.join("main.rs"),
    ];
    if declarers.iter().any(|d| declares(root, d, name)) {
        return None;
    }
    if name == "tests" || name.ends_with("_tests") {
        return wrong("its parent module does not declare it (`#[cfg(test)] mod <name>;`)");
    }
    wrong("no module declares it, so it never compiles")
}

/// Refuses the test files the tester ADDED (absent from `head`) that sit in no existing
/// test module. Edits of existing files are not placed anew.
pub(super) fn validate(root: &Path, head: &str, paths: &[String]) -> git::Result<()> {
    let listing = git::git_raw(root, &["ls-tree", "-r", "--name-only", "-z", head])?;
    let tracked: BTreeSet<String> = listing
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect();
    let problems: Vec<String> = paths
        .iter()
        .filter(|p| !tracked.contains(*p) && root.join(p).is_file())
        .filter_map(|p| refusal(root, &tracked, p))
        .collect();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}
