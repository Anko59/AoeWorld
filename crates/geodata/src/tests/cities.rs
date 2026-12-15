use super::*;
use std::io::Write;
use zip::{ZipWriter, write::SimpleFileOptions};

fn archive(member: &str, data: &[u8]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file(member, SimpleFileOptions::default())
        .unwrap();
    writer.write_all(data).unwrap();
    writer.finish().unwrap().into_inner()
}

#[test]
fn extracts_only_the_bounded_utf8_gazetteer_member() {
    let data = "1\tÎle du Nord\tIle du Nord\t\t49.0\t2.0\tP\tPPL\tFR\t\t\t\t\t\t30000\n";
    let zipped = archive(CITY_MEMBER, data.as_bytes());
    assert_eq!(unzip_cities(&zipped, 1024).unwrap(), data.as_bytes());
    assert!(unzip_cities(&zipped, 4).is_err());
    assert!(unzip_cities(&archive("unexpected.txt", data.as_bytes()), 1024).is_err());
    assert!(unzip_cities(&archive(CITY_MEMBER, &[0xff]), 1024).is_err());
}

#[test]
fn the_worker_returns_a_cached_gazetteer_without_downloading() {
    let root = std::env::temp_dir().join(format!("aoe-gazetteer-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(CITY_MEMBER), "1\tParis\n").unwrap();
    for member in REGION_MEMBERS {
        std::fs::write(root.join(member), "FR.A8\tIle-de-France\n").unwrap();
    }
    let request = serde_json::json!({"operation": "acquire_city_gazetteer", "cache_root": root});
    let request = serde_json::from_value(request).unwrap();
    let response = crate::execute(request).unwrap();
    assert_eq!(
        response,
        crate::WorkerResponse::CityGazetteer {
            path: root.join(CITY_MEMBER)
        }
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn region_names_must_look_like_code_name_records() {
    assert!(
        check_region_names("FR.A8\tÎle-de-France\tIle-de-France\t3012874\n".as_bytes()).is_ok()
    );
    assert!(check_region_names(b"<html>blocked</html>").is_err());
    assert!(check_region_names(&[0xff]).is_err());
}
