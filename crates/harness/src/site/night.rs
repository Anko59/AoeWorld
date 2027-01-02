//! Last night's game on the first page: its film, made by the nightly game's own run, in the game
//! itself or drawn as a map (docs/scale/nightly-film.md). The pages job takes the newest one from `dev`; a
//! night without a new game keeps the last film with its own date.
use super::collect::{Reader, Result};
use crate::ci_report::format::escape;
use serde_json::Value;
use std::{fs, io::Read, path::Path};

const ARTIFACT: &str = "nightly-film-checked";
// A nightly run was already in flight when the cut started refusing bad frames.
// Until the first checked upload, only the film reviewed from run 52590616182
// may be used. Re-running that workflow produces a different artifact ID.
const REVIEWED: u64 = 18_182_690_074;
/// The files of a film: their names, and the most bytes each may have.
pub(crate) const FILES: [(&str, u64); 3] = [
    ("night/film.mp4", 12 << 20),
    ("night/still.jpg", 1 << 20),
    ("night/film.json", 4 << 10),
];

/// Whether `bytes` are what the file `name` of a film holds, so that nothing else is published.
pub(crate) fn is_film(name: &str, bytes: &[u8]) -> bool {
    let Some((_, most)) = FILES.iter().find(|(file, _)| *file == name) else {
        return false;
    };
    let right = match name.rsplit('.').next() {
        Some("mp4") => bytes.get(4..8) == Some(b"ftyp"),
        Some("jpg") => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        _ => caption(bytes).is_some(),
    };
    right && bytes.len() as u64 <= *most
}

/// Place, and the line under it; the file may hold nothing else.
fn caption(bytes: &[u8]) -> Option<(String, String)> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    let row = value.as_object().filter(|row| row.len() == 3)?;
    let text = |field: &str| row.get(field)?.as_str().map(str::to_owned);
    text("day")?;
    Some((text("name")?, text("under")?))
}

fn unpacked(archive: &[u8], name: &str, most: u64) -> Option<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(archive)).ok()?;
    let entry = archive.by_name(name.strip_prefix("night/")?).ok()?;
    let mut bytes = Vec::new();
    entry.take(most + 1).read_to_end(&mut bytes).ok()?;
    is_film(name, &bytes).then_some(bytes)
}

/// Whether an artifact comes from this repository's `dev`: a pull request may upload the same name.
pub(super) fn from_dev(artifact: &Value) -> bool {
    let of = |field: &str| artifact.pointer(&format!("/workflow_run/{field}"));
    of("head_branch").and_then(Value::as_str) == Some("dev")
        && of("repository_id").is_some()
        && of("repository_id") == of("head_repository_id")
        && artifact.get("expired").and_then(Value::as_bool) != Some(true)
}

pub(super) fn latest(reader: &Reader) -> Result<Option<u64>> {
    let path = format!("repos/{}/actions/artifacts?name=", reader.repository);
    let found = reader.pages(&format!("{path}{ARTIFACT}"), "artifacts", 1)?;
    if let Some(newest) = found
        .iter()
        .filter(|artifact| from_dev(artifact) && artifact["name"] == ARTIFACT)
        .max_by_key(|artifact| artifact.get("created_at").and_then(Value::as_str))
    {
        return Ok(newest["id"].as_u64());
    }
    let prior = reader.pages(&format!("{path}nightly-film"), "artifacts", 1)?;
    Ok(prior
        .iter()
        .any(|a| from_dev(a) && a["name"] == "nightly-film" && a["id"] == REVIEWED)
        .then_some(REVIEWED))
}

/// Puts the newest film into `data`; false when there is none.
pub(crate) fn fetch(reader: &Reader, data: &Path) -> Result<bool> {
    let Some(id) = latest(reader)? else {
        return Ok(false);
    };
    let archive = (reader.bytes)(&format!(
        "repos/{}/actions/artifacts/{id}/zip",
        reader.repository
    ))?;
    let files = FILES
        .iter()
        .map(|(name, most)| Some((*name, unpacked(&archive, name, *most)?)))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| format!("artifact {id} is no film"))?;
    fs::create_dir_all(data.join("night")).map_err(|e| e.to_string())?;
    for (name, bytes) in files {
        fs::write(data.join(name), bytes).map_err(|e| e.to_string())?;
    }
    Ok(true)
}

/// Place and line of the film in `data`, when all of it is there.
pub(crate) fn stored(data: &Path) -> Option<(String, String)> {
    let whole = FILES
        .iter()
        .all(|(name, _)| fs::read(data.join(name)).is_ok_and(|bytes| is_film(name, &bytes)));
    caption(&fs::read(data.join(FILES[2].0)).ok()?).filter(|_| whole)
}

/// Copies the film beside the pages.
pub(crate) fn write(data: &Path, out: &Path) -> std::io::Result<()> {
    fs::create_dir_all(out.join("night"))?;
    for (name, _) in FILES {
        fs::copy(data.join(name), out.join(name))?;
    }
    Ok(())
}

/// The first page's section; empty without a film.
pub(crate) fn section(film: Option<&(String, String)>) -> String {
    let Some((name, under)) = film else {
        return String::new();
    };
    let (name, under) = (escape(name), escape(under));
    format!(
        r#"<section id="night" aria-label="The nightly game"><h2>The nightly game: {name}</h2><p class="note">{under}.</p><video controls preload="none" playsinline poster="night/still.jpg" src="night/film.mp4"></video><p class="note">Water and heights, simplified for the game: ETOPO 2022 (NOAA), Natural Earth, HydroLAKES and HydroRIVERS (HydroSHEDS). Plant cover in films of the game itself, simplified: <a href="https://doi.org/10.5281/zenodo.3526620">Potential biome v0.2</a> by Tomislav Hengl (Zenodo 3526620), <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a>. Place names: GeoNames. <a href="https://github.com/Anko59/AoeWorld/blob/dev/docs/geodata/licences.md">Sources and licences</a>, among them <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>.</p></section>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    const MP4: &[u8] = b"\0\0\0\x20ftypisom";
    const JPG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0];
    const TEXT: &[u8] =
        br#"{"name":"Vistula","day":"25 December 2026","under":"The game of <25>"}"#;

    fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn reader(artifacts: Value, archive: Vec<u8>) -> Reader<'static> {
        Reader {
            repository: "o/r".into(),
            json: Box::new(move |_| Ok(json!({ "artifacts": artifacts }))),
            bytes: Box::new(move |path| {
                assert_eq!(path, "repos/o/r/actions/artifacts/2/zip");
                Ok(archive.clone())
            }),
            git: Box::new(|_| Err("no git".into())),
        }
    }

    fn artifact(id: u64, at: &str, branch: &str, from: u64) -> Value {
        json!({"id": id, "name": ARTIFACT, "created_at": at, "expired": false,
            "workflow_run": {"head_branch": branch, "repository_id": 1, "head_repository_id": from}})
    }

    #[test]
    fn the_newest_film_of_dev_is_shown_and_never_one_of_a_pull_request_or_a_fork() {
        let data = tempfile::tempdir().unwrap();
        let artifacts = json!([
            artifact(1, "2026-12-24T09:00:00Z", "dev", 1),
            artifact(2, "2026-12-25T09:00:00Z", "dev", 1),
            artifact(3, "2026-12-26T09:00:00Z", "feat/x", 1),
            artifact(4, "2026-12-26T09:00:00Z", "dev", 7),
        ]);
        let archive = zipped(&[("film.mp4", MP4), ("still.jpg", JPG), ("film.json", TEXT)]);
        assert_eq!(stored(data.path()), None);
        assert!(fetch(&reader(artifacts, archive), data.path()).unwrap());
        let film = stored(data.path()).unwrap();
        let html = section(Some(&film));
        assert!(
            html.contains("Vistula") && html.contains("&lt;25&gt;"),
            "{html}"
        );
        assert_eq!(section(None), "");
        assert!(!fetch(&reader(json!([]), vec![]), data.path()).unwrap());
        assert!(stored(data.path()).is_some(), "the last film stays");
    }

    #[test]
    fn an_archive_with_anything_else_in_a_films_place_is_refused() {
        let data = tempfile::tempdir().unwrap();
        let list: &[u8] = br#"{"units":[{"player":1}],"name":"x","under":"y"}"#;
        for files in [
            vec![("film.mp4", MP4), ("still.jpg", JPG)],
            vec![("film.mp4", MP4), ("still.jpg", MP4), ("film.json", TEXT)],
            vec![("film.mp4", MP4), ("still.jpg", JPG), ("film.json", list)],
        ] {
            let artifacts = json!([artifact(2, "2026-12-25T09:00:00Z", "dev", 1)]);
            let error = fetch(&reader(artifacts, zipped(&files)), data.path()).unwrap_err();
            assert!(error.contains("no film"), "{error}");
        }
        assert!(!data.path().join("night").exists());
    }
}
