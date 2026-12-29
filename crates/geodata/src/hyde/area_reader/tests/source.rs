use super::*;
use aoe_map::{MapRequest, Ratio};

use std::{
    fs::{self, File},
    io::Write,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use zip::{ZipWriter, write::SimpleFileOptions};

#[test]
fn fixed_fiji_page_uses_two_bounded_source_windows_across_the_dateline() {
    let archive = global_mask_fixture();
    let request = MapRequest {
        center_latitude_e7: -178_000_000,
        center_longitude_e7: 1_798_000_000,
        requested_side_meters: 80_000,
        compression: Ratio::new(80, 1).expect("valid compression"),
        ..MapRequest::default()
    };
    let transform = super::super::target_to_wgs84(request).expect("projection transform");
    let side = request
        .estimate()
        .expect("valid Fiji footprint")
        .effective_side_meters;
    let (targets, _) = super::super::target_page(
        &transform,
        side,
        80,
        super::super::PageBounds {
            x: 0,
            y: 0,
            width: 64,
            height: 64,
        },
        request,
    )
    .expect("transformed Fiji target page");
    let longitudes = targets
        .iter()
        .flat_map(|target| &target.polygon)
        .map(|point| point.longitude_degrees)
        .collect::<Vec<_>>();
    assert!(longitudes.iter().any(|longitude| *longitude > 180.0));
    assert!(
        longitudes
            .iter()
            .all(|longitude| (179.0..181.0).contains(longitude))
    );

    let raster =
        RasterSource::open(&archive.path, HYDE_600_MEMBERS[3]).expect("open global mask fixture");
    let windows = raster
        .windows_for_targets(&targets)
        .expect("split Fiji target page");
    assert_eq!(windows.len(), 2);
    assert!(
        windows
            .iter()
            .map(|window| window.pixels.width)
            .sum::<usize>()
            < 10
    );
    assert!(
        windows
            .iter()
            .map(|window| window.pixels.width * window.pixels.height)
            .sum::<usize>()
            < 100
    );
    assert_ne!(
        windows[0].longitude_offset_degrees,
        windows[1].longitude_offset_degrees
    );
}

struct ArchiveFixture {
    root: std::path::PathBuf,
    path: std::path::PathBuf,
}

impl Drop for ArchiveFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn global_mask_fixture() -> ArchiveFixture {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let serial = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "aoe-hyde-global-mask-{}-{timestamp}-{serial}",
        std::process::id()
    ));
    fs::create_dir(&root).expect("fixture directory");
    let mut grid = String::from(
        "ncols 360\nnrows 180\nxllcorner -180\nyllcorner -90\ncellsize 1\nNODATA_value -9999\n",
    );
    let row = format!("{}\n", "1 ".repeat(360));
    for _ in 0..180 {
        grid.push_str(&row);
    }
    archive_with_root(root, "supplementary.zip", &[(HYDE_600_MEMBERS[3], &grid)])
}

fn archive_with_root(
    root: std::path::PathBuf,
    filename: &str,
    members: &[(&str, &str)],
) -> ArchiveFixture {
    let path = root.join(filename);
    let mut output = ZipWriter::new(File::create(&path).expect("fixture archive"));
    for (member, grid) in members {
        output
            .start_file(*member, SimpleFileOptions::default())
            .expect("archive member");
        output.write_all(grid.as_bytes()).expect("archive grid");
    }
    output.finish().expect("finish archive");
    ArchiveFixture { root, path }
}
