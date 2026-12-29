use std::fs;

#[test]
fn playwright_reports_never_overwrite_a_file_or_follow_a_symlink() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("report.json");
    let link = temp.path().join("link.json");
    fs::write(&path, "keep").unwrap();
    symlink(&path, &link).unwrap();
    for file in [&path, &link] {
        assert!(super::JsonOutput::create(file, "Playwright").is_err());
    }
    assert_eq!(fs::read_to_string(path).unwrap(), "keep");
}

#[test]
fn retained_playwright_output_rejects_growth_before_writing_excess_bytes() {
    use std::io::Write;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("report.json");
    let mut output = super::JsonOutput::create(&path, "Playwright").unwrap();
    let chunk = vec![b'x'; 1024 * 1024];
    output.write_all(&chunk).unwrap();
    assert!(
        output
            .write_all(b"x")
            .unwrap_err()
            .to_string()
            .contains("line limit exceeded")
    );
    assert_eq!(fs::metadata(&path).unwrap().len(), 1024 * 1024);
    let path = temp.path().join("report-total.json");
    let mut output = super::JsonOutput::create(&path, "Playwright").unwrap();
    let mut chunk = chunk;
    chunk[0] = b'\n';
    for _ in 0..16 {
        output.write_all(&chunk).unwrap();
    }
    assert!(
        output
            .write_all(b"\n")
            .unwrap_err()
            .to_string()
            .contains("total limit exceeded")
    );
    assert_eq!(fs::metadata(&path).unwrap().len(), 16 * 1024 * 1024);
}
