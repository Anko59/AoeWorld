use super::super::describe::parse_probe;

#[test]
fn ffmpeg_banners_give_duration_and_sound() {
    let silent = "Input #0, matroska,webm, from '/video':\n  Duration: 00:00:48.60, start: 0.000000, bitrate: 282 kb/s\n  Stream #0:0: Video: vp8";
    assert_eq!(parse_probe(silent), Some((49, false)));
    let voiced = "Input #0, matroska, from '/video':\n  Duration: 00:01:59.00, start\n  Stream #0:0: Video: vp8\n  Stream #0:1: Audio: opus, 48000 Hz";
    assert_eq!(parse_probe(voiced), Some((119, true)));
    let metadata_only = "Input #0, matroska, from '/video':\n  Metadata: comment=Duration: 00:00:01.00, Audio:\n  Duration: 00:02:01.00, start\n  Stream #0:0: Video: vp8";
    assert_eq!(parse_probe(metadata_only), Some((121, false)));
    assert_eq!(
        parse_probe(
            "Input #0, wav, from '/audio':\n  Duration: 00:00:10.00\n  Stream #0:0: Audio: pcm"
        ),
        None
    );
    assert_eq!(parse_probe("/video: Invalid data found"), None);
}

#[test]
fn gh_uploaded_video_is_moved_before_the_review() {
    let before = "A change.\n\n### ✅ How\n\nReview.\n";
    let after =
        format!("{before}\n![demo.mp4](https://github.com/user-attachments/assets/abc123)\n");
    let updated = super::super::describe::place_video(before, &after);
    assert!(
        updated.contains("A change.\n\n🎬 Showcase:\n\nhttps://github.com/user-attachments/assets/abc123\n\n### ✅ How"),
        "{updated}"
    );
    assert_eq!(updated.matches("user-attachments/assets/abc123").count(), 1);
}

#[test]
fn attachment_diff_preserves_old_screenshot_and_only_uses_new_video() {
    let screenshot = "https://github.com/user-attachments/assets/screenshot";
    let video = "https://github.com/user-attachments/assets/video";
    let before = format!("### 🎯 Why\n\n![screenshot]({screenshot})\n\n### 🛠️ What\n\nChange.\n");
    let after = format!("{before}\n![video]({video})\n");
    let updated = super::super::describe::place_video(&before, &after);
    assert!(
        updated.contains(&format!("![screenshot]({screenshot})")),
        "{updated}"
    );
    assert!(
        updated.contains(&format!("🎬 Showcase:\n\n{video}\n\n")),
        "{updated}"
    );
    assert_eq!(updated.matches(screenshot).count(), 1);
    assert_eq!(updated.matches(video).count(), 1);
    assert!(!updated.contains(&format!("🎬 Showcase:\n{screenshot}")));
}

#[test]
fn preexisting_attachments_are_not_rewritten_as_the_uploaded_video() {
    let before =
        "### 🛠️ What\n\nChange.\n\n![old](https://github.com/user-attachments/assets/existing)\n";
    let updated = super::super::describe::place_video(before, before);
    assert_eq!(updated, before);
}

#[test]
fn ship_video_extensions_match_github_attachment_formats() {
    use std::path::Path;
    for path in ["clip.mp4", "clip.MOV", "clip.webm"] {
        assert!(super::super::github::attachable_video(Path::new(path)));
    }
    for path in ["clip.mkv", "clip.avi", "clip"] {
        assert!(!super::super::github::attachable_video(Path::new(path)));
    }
}

#[test]
fn only_safely_named_videos_are_attached() {
    use super::super::github::attachable_video;
    use std::path::Path;
    assert!(attachable_video(Path::new("/tmp/showcase-1.webm")));
    assert!(attachable_video(Path::new("demo.MP4")));
    for bad in [
        "demo#alt.mp4",
        "my demo.mp4",
        "x.mp4)\n\n### How.mp4",
        "clip.gif",
    ] {
        assert!(!attachable_video(Path::new(bad)), "{bad:?}");
    }
}

#[test]
fn a_failed_probe_is_reported_as_the_probe_not_the_video() {
    use super::super::showcase::check::probe_failure;
    let video = std::path::Path::new("/v/a.webm");
    assert_eq!(
        probe_failure(
            video,
            "Invalid data found when processing input\nmake: *** Error 1\n"
        ),
        "/v/a.webm is not a readable video"
    );
    let refused = "resource admission: MemAvailable 3001868 KiB is below the 3145728 KiB floor; refusing immediately\nmake: *** [video-probe] Error 76\n";
    let message = probe_failure(video, refused);
    assert!(
        message.contains("was refused, not the video") && message.contains("MemAvailable"),
        "{message}"
    );
}
