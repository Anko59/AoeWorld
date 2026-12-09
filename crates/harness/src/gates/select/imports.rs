//! The import graph of the Playwright helpers: a helper under `browser/tests` that no area names
//! runs the specs that import it (or name it in a `new URL(..., import.meta.url)`), directly or through
//! other helpers.
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::{Component, Path, PathBuf},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// For each source file under `browser/tests` (from `browser/`), the files that import it.
pub(crate) type Importers = BTreeMap<String, BTreeSet<String>>;

pub(crate) fn load(browser: &Path) -> Result<Importers> {
    let mut files = BTreeMap::new();
    walk(&browser.join("tests"), browser, &mut files)?;
    let mut importers = Importers::new();
    for (file, text) in &files {
        for specifier in relative_specifiers(text) {
            if let Some(target) = resolve(file, &specifier, &files) {
                importers.entry(target).or_default().insert(file.clone());
            }
        }
    }
    Ok(importers)
}

/// The spec files that reach `file` through imports, from `browser/`.
pub(crate) fn specs_reaching(importers: &Importers, file: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::from([file.to_owned()]);
    let mut pending = vec![file.to_owned()];
    while let Some(next) = pending.pop() {
        for importer in importers.get(&next).into_iter().flatten() {
            if seen.insert(importer.clone()) {
                pending.push(importer.clone());
            }
        }
    }
    seen.into_iter()
        .filter(|path| path.ends_with(".spec.ts"))
        .collect()
}

fn walk(directory: &Path, browser: &Path, found: &mut BTreeMap<String, String>) -> Result<()> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            walk(&path, browser, found)?;
        } else if ["ts", "js", "mjs"]
            .contains(&path.extension().and_then(|e| e.to_str()).unwrap_or(""))
        {
            let name = path
                .strip_prefix(browser)?
                .to_string_lossy()
                .replace('\\', "/");
            found.insert(name, fs::read_to_string(&path)?);
        }
    }
    Ok(())
}

/// Every quoted `./` or `../` string: an import, a `require`, or a `new URL(..., import.meta.url)`
/// path to a fixture script. Strings that resolve to no source file are dropped by the caller.
fn relative_specifiers(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for quote in ['"', '\''] {
        for (at, _) in text.match_indices(quote) {
            let rest = &text[at + 1..];
            if rest.starts_with("./") || rest.starts_with("../") {
                if let Some(end) = rest.find(quote) {
                    found.push(rest[..end].to_owned());
                }
            }
        }
    }
    found
}

fn resolve(from: &str, specifier: &str, files: &BTreeMap<String, String>) -> Option<String> {
    let mut base = PathBuf::from(from);
    base.pop();
    for part in Path::new(specifier).components() {
        match part {
            Component::ParentDir => {
                base.pop();
            }
            Component::Normal(name) => base.push(name),
            _ => {}
        }
    }
    let base = base.to_string_lossy().replace('\\', "/");
    let stem = base
        .strip_suffix(".js")
        .or_else(|| base.strip_suffix(".mjs"))
        .unwrap_or(&base);
    [
        base.clone(),
        format!("{base}.ts"),
        format!("{base}.js"),
        format!("{stem}.ts"),
        format!("{base}/index.ts"),
    ]
    .into_iter()
    .find(|candidate| files.contains_key(candidate))
}
