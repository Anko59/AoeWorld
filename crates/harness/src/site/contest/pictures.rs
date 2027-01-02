//! Three pictures of each scene for the contests' page, made by the nightly film's job in the game
//! itself (docs/scale/captains.md). The pages job takes the newest ones from `dev`; each artifact
//! holds all there are, so nothing is kept in the history.
use crate::site::{
    collect::{Reader, Result},
    night::from_dev,
};
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::Read, path::Path};

const ARTIFACT: &str = "contest-pictures";
/// Where the pictures lie in the data, and beside the page.
const KEPT: &str = "contest-pictures";
const SHOWN: &str = "captains/pictures";
/// The scenes that have pictures, each with the name of the scene they show.
const LIST: &str = "pictures.json";
const MOMENTS: [&str; 3] = ["start", "way", "decision"];
const MOST: u64 = 150_000;
const MOST_SCENES: usize = 60;

type List = BTreeMap<String, String>;

fn is_kind(kind: &str) -> bool {
    !kind.is_empty() && kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

/// Whether the site may hold this file.
pub(crate) fn is_shown(relative: &str) -> bool {
    relative == "captains/pictures.json" || is_picture_name(relative)
}

/// Whether this is the place of a picture, whose bytes `is_picture` checks.
pub(crate) fn is_picture_name(relative: &str) -> bool {
    let name = relative
        .strip_prefix(SHOWN)
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(|rest| rest.strip_suffix(".jpg"));
    name.and_then(|name| name.rsplit_once('-'))
        .is_some_and(|(kind, moment)| is_kind(kind) && MOMENTS.contains(&moment))
}

pub(crate) fn is_picture(bytes: &[u8]) -> bool {
    bytes.len() as u64 <= MOST && bytes.starts_with(&[0xff, 0xd8, 0xff])
}

/// The list, which may hold nothing but short names.
fn list(bytes: &[u8]) -> Option<List> {
    let list: List = serde_json::from_slice(bytes).ok()?;
    let short = |name: &str| name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric());
    (list.len() <= MOST_SCENES && list.iter().all(|(kind, name)| is_kind(kind) && short(name)))
        .then_some(list)
}

fn names(list: &List) -> impl Iterator<Item = String> + '_ {
    list.keys()
        .flat_map(|kind| MOMENTS.map(|moment| format!("{kind}-{moment}.jpg")))
}

/// Every file of the archive that the list names, or nothing when one is missing or no picture.
fn unpacked(archive: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(archive)).ok()?;
    let mut read = |name: &str| {
        let entry = archive.by_name(name).ok()?;
        let mut bytes = Vec::new();
        entry.take(MOST + 1).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    };
    let text = read(LIST)?;
    let list = list(&text)?;
    let mut files = vec![(LIST.to_owned(), text)];
    for name in names(&list) {
        let bytes = read(&name).filter(|bytes| is_picture(bytes))?;
        files.push((name, bytes));
    }
    Some(files)
}

/// Puts the newest pictures into `data`; false when there are none.
pub(crate) fn fetch(reader: &Reader, data: &Path) -> Result<bool> {
    let path = format!(
        "repos/{}/actions/artifacts?name={ARTIFACT}",
        reader.repository
    );
    let found = reader.pages(&path, "artifacts", 1)?;
    let newest = found
        .iter()
        .filter(|artifact| from_dev(artifact) && artifact["name"] == ARTIFACT)
        .max_by_key(|artifact| artifact.get("created_at").and_then(Value::as_str));
    let Some(id) = newest.and_then(|artifact| artifact["id"].as_u64()) else {
        return Ok(false);
    };
    let archive = (reader.bytes)(&format!(
        "repos/{}/actions/artifacts/{id}/zip",
        reader.repository
    ))?;
    let files = unpacked(&archive).ok_or_else(|| format!("artifact {id} holds no pictures"))?;
    let kept = data.join(KEPT);
    fs::create_dir_all(&kept).map_err(|e| e.to_string())?;
    for (name, bytes) in files {
        fs::write(kept.join(name), bytes).map_err(|e| e.to_string())?;
    }
    Ok(true)
}

/// Copies the pictures of `data` beside the page, when there are any and all are there.
pub(crate) fn write(data: &Path, out: &Path) -> std::io::Result<()> {
    let kept = data.join(KEPT);
    let Some(list) = fs::read(kept.join(LIST))
        .ok()
        .and_then(|bytes| list(&bytes))
    else {
        return Ok(());
    };
    let whole = |name: String| fs::read(kept.join(name)).is_ok_and(|bytes| is_picture(&bytes));
    if !names(&list).all(whole) {
        return Ok(());
    }
    fs::create_dir_all(out.join(SHOWN))?;
    for name in names(&list) {
        fs::copy(kept.join(&name), out.join(SHOWN).join(&name))?;
    }
    fs::copy(kept.join(LIST), out.join("captains").join(LIST))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    const JPG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0];
    const TEXT: &[u8] = br#"{"open-town":"00ff"}"#;

    fn reader(files: &[(&str, &[u8])]) -> Reader<'static> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        let archive = zip.finish().unwrap().into_inner();
        let artifact = |id: u64, at: &str, branch: &str| {
            json!({"id": id, "name": ARTIFACT, "created_at": at, "expired": false,
                "workflow_run": {"head_branch": branch, "repository_id": 1, "head_repository_id": 1}})
        };
        let artifacts = json!({"artifacts": [
            artifact(1, "2027-01-02T09:00:00Z", "dev"),
            artifact(2, "2027-01-03T09:00:00Z", "dev"),
            artifact(3, "2027-01-04T09:00:00Z", "feat/x"),
        ]});
        Reader {
            repository: "o/r".into(),
            json: Box::new(move |_| Ok(artifacts.clone())),
            bytes: Box::new(move |path| {
                assert_eq!(path, "repos/o/r/actions/artifacts/2/zip");
                Ok(archive.clone())
            }),
            git: Box::new(|_| Err("no git".into())),
        }
    }

    #[test]
    fn the_newest_pictures_of_dev_stand_beside_the_page_and_pass_its_guard() {
        let (data, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        write(data.path(), out.path()).unwrap();
        assert!(!out.path().join(SHOWN).exists(), "a page without pictures");
        let files = [
            (LIST, TEXT),
            ("open-town-start.jpg", JPG),
            ("open-town-way.jpg", JPG),
            ("open-town-decision.jpg", JPG),
            ("elsewhere.save", TEXT),
        ];
        assert!(fetch(&reader(&files), data.path()).unwrap());
        assert!(!data.path().join(KEPT).join("elsewhere.save").exists());
        write(data.path(), out.path()).unwrap();
        assert_eq!(
            fs::read(out.path().join("captains/pictures.json")).unwrap(),
            TEXT
        );
        let problems = || crate::site::guard::check(out.path());
        assert!(problems().is_empty(), "{:?}", problems());
        fs::write(out.path().join(SHOWN).join("open-town-way.jpg"), TEXT).unwrap();
        assert_eq!(problems().len(), 1);
    }

    #[test]
    fn an_archive_without_a_picture_or_with_something_else_in_its_place_is_refused() {
        let data = tempfile::tempdir().unwrap();
        let of = |text: &'static [u8], way: &'static [u8]| {
            [
                (LIST, text),
                ("open-town-start.jpg", JPG),
                ("open-town-way.jpg", way),
                ("open-town-decision.jpg", JPG),
            ]
        };
        for files in [
            &of(TEXT, TEXT)[..],
            &of(br#"{"../open-town":"00ff"}"#, JPG)[..],
            &of(br#"{"open-town":{"units":[]}}"#, JPG)[..],
            &of(TEXT, JPG)[..3],
        ] {
            assert!(fetch(&reader(files), data.path()).is_err());
        }
        assert!(!data.path().join(KEPT).exists());
        for name in [
            "captains/pictures/x-start.png",
            "captains/pictures/../x-way.jpg",
        ] {
            assert!(!is_shown(name), "{name}");
        }
    }
}
