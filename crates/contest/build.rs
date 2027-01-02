//! Lists the minds in `captains/`: one file each, checked before it is compiled.
#[path = "src/entry.rs"]
mod entry;
#[path = "src/fingerprint.rs"]
mod fingerprint;

use std::{error::Error, fmt::Write, fs, path::Path};

/// What decides a fight: when one of these changes, earlier results no longer add up.
const RULES: [&str; 8] = [
    "../simulation/src/game_world/economy/captain",
    "src/captains/scenes.json",
    "src/captains/scene.rs",
    "src/captains/ground.rs",
    "src/captains/deploy.rs",
    "src/captains/controls.rs",
    "src/captains/trial.rs",
    "src/draw.rs",
];

/// The `.rs` and `.json` files at `path`, in the order of their names.
fn files(path: &Path) -> Result<Vec<std::path::PathBuf>, Box<dyn Error>> {
    if path.is_file() {
        return Ok(vec![path.to_owned()]);
    }
    let mut found = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            found.extend(files(&entry.path())?);
        } else {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/entry.rs");
    println!("cargo:rerun-if-changed=src/fingerprint.rs");
    println!("cargo:rerun-if-changed=captains");
    let mut rules = Vec::new();
    for path in RULES {
        println!("cargo:rerun-if-changed={path}");
        for file in files(Path::new(path))? {
            rules.push(fs::read(file)?);
        }
    }
    println!(
        "cargo:rustc-env=CONTEST_RULES={}",
        fingerprint::of(rules.iter().map(Vec::as_slice))
    );
    let root = fs::canonicalize(".")?;
    let (mut modules, mut list) = (String::new(), String::new());
    for path in files(Path::new("captains"))? {
        if path.extension().is_none_or(|kind| kind != "rs") {
            continue;
        }
        let shown = path.display();
        if fs::symlink_metadata(&path)?.file_type().is_symlink()
            || path.parent() != Some(Path::new("captains"))
        {
            return Err(format!("{shown}: a mind is one plain file in captains/").into());
        }
        let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("");
        let source = fs::read_to_string(&path)?;
        let idea = entry::check(name, &source).map_err(|why| format!("{shown}: {why}"))?;
        let mark = fingerprint::of([source.as_bytes()]);
        writeln!(
            modules,
            "#[path = {:?}]\nmod mind_{name};",
            root.join(&path)
        )?;
        writeln!(
            list,
            "    Candidate {{ name: {name:?}, idea: {idea:?}, source: {mark:?}, build: || Arc::new(<mind_{name}::Mind as Default>::default()) }},"
        )?;
    }
    fs::write(
        Path::new(&std::env::var("OUT_DIR")?).join("minds.rs"),
        format!("{modules}\npub(super) const CANDIDATES: &[Candidate] = &[\n{list}];\n"),
    )?;
    Ok(())
}
