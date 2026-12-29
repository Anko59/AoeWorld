use super::*;
use std::{
    io::Write,
    sync::atomic::{AtomicU64, Ordering},
};
use zip::{ZipWriter, write::SimpleFileOptions};

#[test]
fn production_area_path_prepares_the_offline_archive_fixture_deterministically() {
    let archives = test_hyde_archives();
    let prepared = prepare_hyde_area_600(
        &archives.baseline,
        &archives.supplementary,
        MapRequest::default(),
        2,
    )
    .expect("prepared area-aware HYDE fixture");

    assert_eq!(prepared.field.levels[0].samples_per_axis, 2);
    let page = prepared
        .pages
        .iter()
        .find(|page| page.level == 0)
        .expect("base page");
    assert_eq!(page.crop_percent, [40; 4]);
    assert_eq!(page.grazing_percent, [30; 4]);
    assert_eq!(page.population_pressure_per_square_kilometer, [2; 4]);

    let repeated = prepare_hyde_area_600(
        &archives.baseline,
        &archives.supplementary,
        MapRequest::default(),
        2,
    )
    .expect("repeated area-aware HYDE fixture");
    assert_eq!(repeated.field, prepared.field);
    assert_eq!(repeated.pages, prepared.pages);
}

#[test]
fn production_archive_stream_prepares_the_independent_1024_axis() {
    let archives = test_hyde_archives();
    let prepared = prepare_hyde_area_600(
        &archives.baseline,
        &archives.supplementary,
        MapRequest::default(),
        1_024,
    )
    .expect("streamed full historical grid from bounded archive windows");
    assert_eq!(prepared.field.levels[0].samples_per_axis, 1_024);
    assert_eq!(prepared.field.levels.last().unwrap().samples_per_axis, 1);
    assert_eq!(prepared.pages.len(), 347);
    assert!(
        prepared.pages[0]
            .crop_percent
            .iter()
            .all(|value| *value == 40)
    );
}

#[test]
fn rejects_invalid_hyde_archives_and_member_paths() {
    let archives = test_hyde_archives();
    assert!(extract_member(&archives.baseline, "../../outside.asc").is_err());
    let invalid = archives.root.join("invalid.zip");
    fs::write(&invalid, b"not a ZIP archive").expect("invalid archive");
    assert!(matches!(
        prepare_hyde_lake_coverage(&invalid, MapRequest::default(), 2),
        Err(GeodataError::Preparation(_))
    ));
}

fn test_hyde_archives() -> TestArchives {
    test_hyde_archives_with_crop("4")
}

fn test_hyde_archives_with_crop(crop_value: &str) -> TestArchives {
    static NEXT_ARCHIVE: AtomicU64 = AtomicU64::new(0);
    let serial = NEXT_ARCHIVE.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "aoe-hyde-full-test-{}-{serial}",
        std::process::id()
    ));
    fs::create_dir_all(&root).expect("test directory");
    let baseline = root.join("baseline.zip");
    let supplementary = root.join("supplementary-full.zip");
    write_zip(
        &baseline,
        &[
            (HYDE_600_MEMBERS[0], crop_value),
            (HYDE_600_MEMBERS[1], "3"),
            (HYDE_600_MEMBERS[2], "20"),
        ],
    );
    write_zip(
        &supplementary,
        &[(HYDE_600_MEMBERS[3], "1"), (HYDE_600_MEMBERS[4], "10")],
    );
    TestArchives {
        root,
        baseline,
        supplementary,
    }
}

fn write_zip(path: &std::path::Path, members: &[(&str, &str)]) {
    let output = File::create(path).expect("test archive");
    let mut zip = ZipWriter::new(output);
    for (member, value) in members {
        zip.start_file(*member, SimpleFileOptions::default())
            .expect("archive member");
        zip.write_all(ascii_grid(value).as_bytes())
            .expect("archive bytes");
    }
    zip.finish().expect("finish archive");
}

fn ascii_grid(value: &str) -> String {
    let mut grid = String::from(
        "ncols 8\nnrows 8\nxllcorner 1\nyllcorner 47\ncellsize 0.5\nNODATA_value -9999\n",
    );
    for _ in 0..8 {
        grid.push_str(&format!(
            "{value} {value} {value} {value} {value} {value} {value} {value}\n"
        ));
    }
    grid
}

struct TestArchives {
    root: std::path::PathBuf,
    baseline: std::path::PathBuf,
    supplementary: std::path::PathBuf,
}

impl Drop for TestArchives {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn production_area_path_prepares_a_full_overview_axis() {
    let archives = test_hyde_archives();
    let prepared = prepare_hyde_area_600(
        &archives.baseline,
        &archives.supplementary,
        MapRequest::default(),
        128,
    )
    .expect("prepared full overview historical grid");

    assert_eq!(prepared.field.levels[0].samples_per_axis, 128);
    assert_eq!(prepared.field.levels.last().unwrap().samples_per_axis, 1);
}
