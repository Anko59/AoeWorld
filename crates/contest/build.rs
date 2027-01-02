//! Lists the minds in `captains/` and `generals/`: one file each, checked before it is compiled.
#[path = "src/entry.rs"]
mod entry;
#[path = "src/fingerprint.rs"]
mod fingerprint;

use std::{error::Error, fmt::Write, fs, path::Path};

/// What decides a fight: when one of these changes, earlier results no longer add up.
const RULES: [&str; 14] = [
    "../simulation/src/game_world/economy/captain",
    "src/arena/campaign.rs",
    "src/arena/goals.rs",
    "src/arena/scene.rs",
    "src/arena/site.rs",
    "src/arena/ground.rs",
    "src/arena/deploy.rs",
    "src/arena/controls.rs",
    "src/arena/town.rs",
    "src/arena/trial.rs",
    "src/draw.rs",
    "src/crash.rs",
    "src/watch.rs",
    "src/workers.rs",
];

/// A league: the directory of its minds, what they answer to, and its own rules.
const LEAGUES: [(&str, &str, &[&str]); 2] = [
    ("captains", "Captain", &["src/captains/scenes.json"]),
    (
        "generals",
        "General",
        &[
            "src/generals/scenes.json",
            "../simulation/src/game_world/economy/general",
        ],
    ),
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
    let root = fs::canonicalize(".")?;
    let (mut modules, mut list) = (String::new(), String::new());
    for (league, office, own) in LEAGUES {
        println!("cargo:rerun-if-changed={league}");
        let mut rules = Vec::new();
        for path in RULES.iter().chain(own) {
            println!("cargo:rerun-if-changed={path}");
            for file in files(Path::new(path))? {
                rules.push(fs::read(file)?);
            }
        }
        println!(
            "cargo:rustc-env=CONTEST_RULES_{}={}",
            league.to_uppercase(),
            fingerprint::of(rules.iter().map(Vec::as_slice))
        );
        let facade = office.to_lowercase();
        for path in files(Path::new(league))? {
            if path.extension().is_none_or(|kind| kind != "rs") {
                continue;
            }
            let shown = path.display();
            if fs::symlink_metadata(&path)?.file_type().is_symlink()
                || path.parent() != Some(Path::new(league))
            {
                return Err(format!("{shown}: a mind is one plain file in {league}/").into());
            }
            let name = path.file_stem().and_then(|n| n.to_str()).unwrap_or("");
            let source = fs::read_to_string(&path)?;
            let idea =
                entry::check(name, &source, &facade).map_err(|why| format!("{shown}: {why}"))?;
            let mark = fingerprint::of([source.as_bytes()]);
            writeln!(
                modules,
                "#[path = {:?}]\nmod {facade}_{name};",
                root.join(&path)
            )?;
            writeln!(
                list,
                "    Candidate {{ name: {name:?}, idea: {idea:?}, source: {mark:?}, build: Build::{office}(|| Arc::new(<{facade}_{name}::Mind as Default>::default())) }},"
            )?;
        }
    }
    fs::write(
        Path::new(&std::env::var("OUT_DIR")?).join("minds.rs"),
        format!("{modules}\nconst CANDIDATES: &[Candidate] = &[\n{list}];\n"),
    )?;
    Ok(())
}
