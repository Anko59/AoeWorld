//! The tournaments of the Captains and the Generals: a page of `crates/contest/page`, and the results the trial adds up in
//! one public file (docs/scale/captains.md). The newest file of a run on `dev` is taken, so that
//! nothing has to write to the repository.
use super::{
    collect::{Reader, Result},
    night::from_dev,
};
use serde_json::Value;
use std::{fs, io::Read, path::Path};

pub(crate) mod pictures;

const MOST: u64 = 4 << 20;
pub(crate) const NAME: &str = "captains.html";
/// Each tournament's file: in the newest artifact of its runs, kept in the history on the
/// `site-data` branch, and beside the page.
const TOURNAMENTS: [Tournament; 2] = [
    Tournament {
        artifact: "captains-ledger",
        file: "captains.json",
        kept: "data/captains.json",
        shown: "captains/captains.json",
    },
    Tournament {
        artifact: "generals-ledger",
        file: "generals.json",
        kept: "data/generals.json",
        shown: "captains/generals.json",
    },
];

struct Tournament {
    artifact: &'static str,
    file: &'static str,
    kept: &'static str,
    shown: &'static str,
}

/// Whether the site may hold this file of results.
pub(crate) fn is_shown(relative: &str) -> bool {
    TOURNAMENTS.iter().any(|it| it.shown == relative)
}
pub(crate) const FILES: [(&str, &str); 2] = [
    (
        "captains/app.js",
        include_str!("../../../contest/page/app.js"),
    ),
    (
        "captains/style.css",
        include_str!("../../../contest/page/style.css"),
    ),
];
const PAGE: &str = include_str!("../../../contest/page/captains.html");

/// Whether `bytes` are results: the lists the page draws, and nothing the guard of the site would
/// refuse, which would hold back every page.
fn is_results(bytes: &[u8]) -> bool {
    let value: Option<Value> = serde_json::from_slice(bytes).ok();
    bytes.len() as u64 <= MOST
        && value.is_some_and(|value| {
            ["minds", "kinds", "runs"]
                .iter()
                .all(|field| value[*field].is_array())
                && value.get("units").is_none()
                && std::str::from_utf8(bytes)
                    .is_ok_and(|text| super::guard::markers(text).next().is_none())
        })
}

/// Puts the newest results into `data`; false when no run has any.
pub(crate) fn fetch(reader: &Reader, data: &Path) -> Result<bool> {
    let mut found = false;
    for tournament in &TOURNAMENTS {
        found |= tournament.fetch(reader, data)?;
    }
    Ok(found)
}

impl Tournament {
    fn fetch(&self, reader: &Reader, data: &Path) -> Result<bool> {
        let path = format!(
            "repos/{}/actions/artifacts?name={}",
            reader.repository, self.artifact
        );
        let found = reader.pages(&path, "artifacts", 1)?;
        let newest = found
            .iter()
            .filter(|artifact| from_dev(artifact) && artifact["name"] == self.artifact)
            .max_by_key(|artifact| artifact.get("created_at").and_then(Value::as_str));
        let Some(id) = newest.and_then(|artifact| artifact["id"].as_u64()) else {
            return Ok(false);
        };
        let archive = (reader.bytes)(&format!(
            "repos/{}/actions/artifacts/{id}/zip",
            reader.repository
        ))?;
        let bytes = unpacked(&archive, self.file)
            .ok_or_else(|| format!("artifact {id} holds no results"))?;
        fs::create_dir_all(data.join("data")).map_err(|e| e.to_string())?;
        fs::write(data.join(self.kept), bytes).map_err(|e| e.to_string())?;
        Ok(true)
    }
}

fn unpacked(archive: &[u8], file: &str) -> Option<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(archive)).ok()?;
    let entry = archive.by_name(file).ok()?;
    let mut bytes = Vec::new();
    entry.take(MOST + 1).read_to_end(&mut bytes).ok()?;
    is_results(&bytes).then_some(bytes)
}

/// The page, its files, and the results when there are any.
pub(crate) fn write(nav: &str, data: &Path, out: &Path) -> std::io::Result<()> {
    fs::create_dir_all(out.join("captains"))?;
    fs::write(out.join(NAME), PAGE.replace("{{NAV}}", nav))?;
    for (file, text) in FILES {
        fs::write(out.join(file), text)?;
    }
    for it in &TOURNAMENTS {
        if let Ok(bytes) = fs::read(data.join(it.kept))
            && is_results(&bytes)
        {
            fs::write(out.join(it.shown), bytes)?;
        }
    }
    pictures::write(data, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn zipped(text: &str) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("generals.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    }

    fn reader(text: &'static str) -> Reader<'static> {
        let artifact = |id: u64, at: &str, branch: &str| {
            json!({"id": id, "name": "generals-ledger", "created_at": at, "expired": false,
                "workflow_run": {"head_branch": branch, "repository_id": 1, "head_repository_id": 1}})
        };
        let artifacts = json!([
            artifact(1, "2027-01-02T09:00:00Z", "dev"),
            artifact(2, "2027-01-03T09:00:00Z", "dev"),
            artifact(3, "2027-01-04T09:00:00Z", "feat/x"),
        ]);
        Reader {
            repository: "o/r".into(),
            json: Box::new(move |_| Ok(json!({ "artifacts": artifacts }))),
            bytes: Box::new(move |path| {
                assert_eq!(path, "repos/o/r/actions/artifacts/2/zip");
                Ok(zipped(text))
            }),
            git: Box::new(|_| Err("no git".into())),
        }
    }

    #[test]
    fn the_newest_results_of_dev_stand_beside_the_page() {
        let (data, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        write("<nav></nav>", data.path(), out.path()).unwrap();
        assert!(
            out.path().join(NAME).is_file() && !out.path().join("captains/generals.json").exists()
        );
        let results = r#"{"minds":[],"kinds":[],"runs":[]}"#;
        assert!(fetch(&reader(results), data.path()).unwrap());
        write("<nav></nav>", data.path(), out.path()).unwrap();
        assert_eq!(
            fs::read_to_string(out.path().join("captains/generals.json")).unwrap(),
            results
        );
    }

    #[test]
    fn a_stage_list_in_their_place_is_refused() {
        let data = tempfile::tempdir().unwrap();
        for text in [
            r#"{"units":[],"minds":[],"kinds":[],"runs":[]}"#,
            r#"{"minds":[{"units":[{"player":1}]}],"kinds":[],"runs":[]}"#,
            r#"{"units":[{"player":1}],"minds":[],"kinds":[],"runs":[]}"#,
            r#"{"minds":[{"name": "footprint"}],"kinds":[],"runs":[]}"#,
            "[]",
        ] {
            assert!(fetch(&reader(text), data.path()).is_err());
        }
        assert!(!data.path().join("data/generals.json").exists());
    }
}
