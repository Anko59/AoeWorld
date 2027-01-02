//! `night-art`: downloads the original art with the owner's key, for the close-ups of the nightly
//! film (docs/scale/nightly-film.md). The key must read one private repository and no other. The
//! log is public, so nothing here prints a name, an address or an answer of GitHub: only counts.
use super::Result;
use serde::Deserialize;
use std::{
    fs::{self, File},
    path::Path,
    process::{Command, Stdio},
};

const KEY: &str = "NIGHT_ART_TOKEN";
/// The civilisation catalogue: a file of the art's repository, and the hash it must have.
const CATALOGUE: &str = "civilisations.json";
pub(crate) const PIN: &str = "gates/benchmark/civilisations.blake3";

/// The pinned hash, 64 hex digits; anything else means no catalogue is pinned yet.
fn pinned(text: &str) -> std::result::Result<String, String> {
    let line = text.trim();
    if line.len() == 64 && line.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(line.to_ascii_lowercase())
    } else {
        Err(format!("{PIN} pins no catalogue yet"))
    }
}

/// Keeps `bytes` at `out` only when they are the pinned catalogue.
fn keep_pinned(bytes: &[u8], pin: &str, out: &Path) -> Result<()> {
    if blake3::hash(bytes).to_hex().as_str() != pin {
        return Err("night-art: the catalogue is not the pinned one".into());
    }
    if let Some(folder) = out.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(out, bytes)?;
    Ok(())
}

#[derive(Debug, Deserialize, PartialEq)]
struct Repository {
    full_name: String,
    private: bool,
}

#[derive(Debug, Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    id: u64,
    size: u64,
    digest: Option<String>,
}

/// The one private repository the key reads. More than one is a key that opens too much.
fn the_one(repositories: Vec<Repository>) -> std::result::Result<String, String> {
    let mut private: Vec<_> = repositories.into_iter().filter(|r| r.private).collect();
    match private.len() {
        1 => Ok(private.remove(0).full_name),
        0 => Err("the key reads no private repository: choose the art's when making it".into()),
        count => Err(format!(
            "the key reads {count} private repositories: make one for the art's only"
        )),
    }
}

/// `gh api` with the key; what goes wrong is said without GitHub's words, which name things.
fn ask(key: &str, path: &str, to: Stdio) -> std::result::Result<Vec<u8>, String> {
    let accept = if path.contains("/releases/assets/") {
        "Accept: application/octet-stream"
    } else if path.contains("/contents/") {
        "Accept: application/vnd.github.raw+json"
    } else {
        "Accept: application/vnd.github+json"
    };
    let output = Command::new("gh")
        .args(["api", path, "-H", accept])
        .env("GH_TOKEN", key)
        .env_remove("GH_DEBUG")
        .stdout(to)
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "gh cannot be started".to_owned())?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err("GitHub refused a request with this key".into())
    }
}

fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> std::result::Result<T, String> {
    // The error would quote the answer.
    serde_json::from_slice(bytes).map_err(|_| "GitHub's answer has another shape".into())
}

fn whole(file: &Path, asset: &Asset) -> Result<bool> {
    let said = Command::new("sha256sum")
        .stdin(File::open(file)?)
        .output()?
        .stdout;
    let said = String::from_utf8_lossy(&said);
    let sum = said.split_whitespace().next().unwrap_or("");
    let expected = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"));
    Ok(fs::metadata(file)?.len() == asset.size && expected == Some(sum))
}

/// What a file is stored as: `part` of the packed art, which `make night-game-film` joins, or not.
fn kind(name: &str) -> &'static str {
    if name.contains(".tar.zst") {
        "part"
    } else {
        "other"
    }
}

/// The key and the one private repository it reads.
fn open() -> Result<(String, String)> {
    let key = std::env::var(KEY).unwrap_or_default();
    if key.is_empty() {
        return Err(format!("{KEY} is empty: the environment night-art has no such secret").into());
    }
    let listed = ask(&key, "user/repos?per_page=100", Stdio::piped())?;
    let repository = the_one(parse(&listed)?)?;
    Ok((key, repository))
}

/// Downloads only the civilisation catalogue to `out`, and keeps it only if it has the pinned
/// hash. Nothing of it is printed.
pub(crate) fn catalogue(out: &Path) -> Result<()> {
    let pin = pinned(&fs::read_to_string(PIN)?)?;
    let (key, repository) = open()?;
    let path = format!("repos/{repository}/contents/{CATALOGUE}");
    let bytes = ask(&key, &path, Stdio::piped())
        .map_err(|_| "the key does not read the civilisation catalogue")?;
    keep_pinned(&bytes, &pin, out)?;
    println!(
        "night-art: the pinned civilisation catalogue arrived, {:.1} MB.",
        bytes.len() as f64 / 1e6
    );
    Ok(())
}

/// Downloads every file of the newest release into `out`, a folder Git ignores.
pub(crate) fn run(out: &Path) -> Result<()> {
    let (key, repository) = open()?;
    let newest = ask(
        &key,
        &format!("repos/{repository}/releases/latest"),
        Stdio::piped(),
    )
    .map_err(|_| "the key does not read the release: give it Contents, read-only")?;
    let mut release: Release = parse(&newest)?;
    if release.assets.is_empty() {
        return Err("the newest release holds no file".into());
    }
    // The parts of the archive are joined in the order of their names.
    release.assets.sort_by(|a, b| a.name.cmp(&b.name));
    fs::create_dir_all(out)?;
    for (at, asset) in release.assets.iter().enumerate() {
        // A name from outside is never a path here.
        let file = out.join(format!("{}-{at:02}", kind(&asset.name)));
        ask(
            &key,
            &format!("repos/{repository}/releases/assets/{}", asset.id),
            File::create(&file)?.into(),
        )?;
        if !whole(&file, asset)? {
            return Err(format!("file {at} arrived broken").into());
        }
    }
    fs::write(
        out.join("names.json"),
        serde_json::to_vec(&release.assets.iter().map(|a| &a.name).collect::<Vec<_>>())?,
    )?;
    let bytes: u64 = release.assets.iter().map(|asset| asset.size).sum();
    println!(
        "night-art: the key works. It reads one private repository; {} files, {:.1} GB, arrived whole.",
        release.assets.len(),
        bytes as f64 / 1e9
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repository(name: &str, private: bool) -> Repository {
        Repository {
            full_name: name.into(),
            private,
        }
    }

    fn read(path: &str) -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        fs::read_to_string(root.join(path)).unwrap()
    }

    #[test]
    fn a_key_opens_one_private_repository_and_a_refusal_names_none() {
        let art = || repository("o/art", true);
        let public = || repository("o/game", false);
        assert_eq!(the_one(vec![public(), art()]).unwrap(), "o/art");
        for wrong in [vec![public()], vec![art(), repository("o/other", true)]] {
            let error = the_one(wrong).unwrap_err();
            assert!(!error.contains("o/"), "{error}");
        }
    }

    #[test]
    fn a_file_is_whole_only_with_the_size_and_the_sum_github_names() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("00");
        fs::write(&file, "art").unwrap();
        let sum = "sha256:3f4a5a3d5e6c";
        let asset = |size, digest: Option<&str>| Asset {
            name: "x".into(),
            id: 1,
            size,
            digest: digest.map(str::to_owned),
        };
        assert!(!whole(&file, &asset(3, Some(sum))).unwrap());
        assert!(!whole(&file, &asset(3, None)).unwrap(), "no sum, no trust");
        let right = "sha256:d3cec99112255db9bf4963f7798562b6a36f1bd0b2016918629e007d474deb70";
        assert!(whole(&file, &asset(3, Some(right))).unwrap());
        assert!(!whole(&file, &asset(4, Some(right))).unwrap());
    }

    #[test]
    fn the_parts_of_the_packed_art_are_told_from_the_other_files() {
        assert_eq!(kind("art-2026.tar.zst.part00"), "part");
        assert_eq!(kind("art-2026.tar.zst"), "part");
        assert_eq!(kind("README.md"), "other");
        assert!("part-02" < "part-10", "the shell joins them in this order");
    }

    #[test]
    fn only_the_pinned_catalogue_is_kept_and_a_placeholder_pins_none() {
        assert!(pinned("PIN-NOT-SET\n").is_err());
        assert!(pinned("").is_err());
        let folder = tempfile::tempdir().unwrap();
        let out = folder.path().join("local-assets/civilisations.json");
        let pin = pinned(&blake3::hash(b"made up").to_hex()).unwrap();
        assert!(keep_pinned(b"another", &pin, &out).is_err());
        assert!(!out.exists());
        keep_pinned(b"made up", &pin, &out).unwrap();
        assert_eq!(fs::read(out).unwrap(), b"made up");
    }

    /// The rules of #2588 for the job that holds the key.
    #[test]
    fn the_key_is_given_to_one_step_on_dev_and_nothing_of_the_art_leaves_the_runner() {
        let workflow = read(".github/workflows/night-art.yml");
        let rules: Vec<&str> = workflow
            .lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .collect();
        let text = rules.join("\n");
        // By hand only, on dev only, and skipped before the environment is named until it is set up.
        assert!(text.contains("\non:\n  workflow_dispatch:\n\npermissions: {}\n"));
        assert!(text.contains("if: github.ref == 'refs/heads/dev' && vars.NIGHT_ART == 'on'\n"));
        assert!(text.contains("environment: night-art\n") && text.contains("ref: dev,"));
        assert_eq!(text.matches("secrets.").count(), 1);
        assert!(text.trim_end().ends_with(
            "- run: make night-art\n        env: { NIGHT_ART_TOKEN: \"${{ secrets.NIGHT_ART_TOKEN }}\" }"
        ));
        for forbidden in [
            "pull_request",
            "artifact",
            "actions/cache",
            "write",
            "inputs.",
        ] {
            assert!(!text.contains(forbidden), "{forbidden}");
        }
        // The film of the nightly game (see the test of its job) uses the key as well, and each
        // leg of the game in one step, for the civilisation catalogue alone.
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
        for entry in fs::read_dir(folder).unwrap().flatten() {
            let other = fs::read_to_string(entry.path()).unwrap();
            let name = entry.file_name();
            // The ranked games and the Captains' trial download the private civilisations; the
            // tests below hold their jobs.
            if name != "night-art.yml"
                && name != "benchmark-nightly.yml"
                && name != "benchmark-leg.yml"
                && name != "nightly.yml"
                && name != "ci.yml"
                && name != "ranked-games.yml"
                && name != "captains.yml"
            {
                assert!(!other.contains("NIGHT_ART_TOKEN"), "{name:?}");
                assert!(!other.contains("environment: night-art"), "{name:?}");
                assert!(!other.contains("NIGHT_ART"), "{name:?}");
            }
        }
    }

    /// The ranked games run other people's programs: the key is in one step, which only downloads.
    #[test]
    fn the_ranked_games_use_the_key_in_one_step_on_dev_only() {
        let text = read(".github/workflows/ranked-games.yml");
        assert_eq!(text.matches("secrets.").count(), 1);
        assert!(text.contains(
            "- run: make night-catalogue NIGHT_CATALOGUE=.cache/private/civilisations.json\n        env: { NIGHT_ART_TOKEN: \"${{ secrets.NIGHT_ART_TOKEN }}\" }\n"
        ));
        assert!(text.contains(
            "github.repository == 'Anko59/AoeWorld' && github.ref == 'refs/heads/dev' && vars.NIGHT_ART == 'on'"
        ));
        assert_eq!(
            text.matches("uses: actions/checkout").count(),
            text.matches("persist-credentials: false").count()
        );
        for forbidden in [
            "pull_request",
            "actions/cache",
            "write",
            "inputs.",
            "path: .cache",
        ] {
            assert!(!text.contains(forbidden), "{forbidden}");
        }
    }
    /// The Captains' trial plays with the civilisations of the nightly game it takes its land from.
    #[test]
    fn the_captains_trial_uses_the_key_in_one_step_on_dev_only() {
        let text = read(".github/workflows/captains.yml");
        assert_eq!(text.matches("secrets.").count(), 1);
        assert!(text.contains(
            "- if: vars.NIGHT_ART == 'on'\n        run: make night-catalogue\n        env: { NIGHT_ART_TOKEN: \"${{ secrets.NIGHT_ART_TOKEN }}\" }\n"
        ));
        assert!(text.contains("\non:\n  workflow_dispatch:\n"));
        assert!(text.contains("    if: github.ref == 'refs/heads/dev'\n"));
        assert!(text.contains("persist-credentials: false"));
        // The best Captain serves under every General.
        assert!(text.contains("echo \"CAPTAIN=--captain $captain --leads-in "));
        assert!(text.contains("$LEAGUE $CAPTAIN --starts"));
        // Only the results leave the runner. The catalogue lies in local-assets.
        assert_eq!(text.matches("          path: .cache/captains\n").count(), 1);
        assert!(
            text.contains("          path: .cache/captains-ledger/${{ inputs.tournament }}.json\n")
        );
        assert_eq!(text.matches("upload-artifact").count(), 2);
        // Somebody else's Captain plays without the network and writes only results.
        let make = read("make/profiling.mk");
        assert!(
            make.contains("$(RESOURCE_RUN) docker run --network none $(JOB_ENV) $(RESOURCE_CAP)")
        );
        assert!(make.contains("CAPTAINS_MOUNTS = $(call BIND_MOUNT,$(ROOT),$(ROOT),readonly)"));
        for forbidden in ["pull_request", "schedule", "write", "cache/save"] {
            assert!(!text.contains(forbidden), "{forbidden}");
        }
    }
}
