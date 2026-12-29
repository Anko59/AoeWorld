//! Validation used before Make builds the showcase images.
use super::Storyboard;
use std::{os::unix::ffi::OsStrExt, path::Path};

pub(crate) use super::media::check;

pub(crate) fn validate_image_value(image: &str) -> Result<(), String> {
    if image.is_empty()
        || !image.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"./_:-".contains(&byte)
        })
    {
        return Err("must match [a-z0-9./_:-]+".into());
    }
    Ok(())
}

pub(super) fn showcase_level() -> Result<Level, String> {
    let name = std::env::var("SHOWCASE_LEVEL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "medium".into());
    Level::parse(&name)
        .ok_or_else(|| format!("SHOWCASE_LEVEL={name}: use low, medium, high or max"))
}

pub(crate) fn validate_manifest_root(root: &Path) -> Result<(), String> {
    let root = root
        .canonicalize()
        .map_err(|error| format!("cannot resolve repository root: {error}"))?;
    if root
        .as_os_str()
        .as_bytes()
        .iter()
        .any(|byte| matches!(byte, b'\n' | b'\r'))
    {
        return Err("showcase manifest paths cannot contain a newline or carriage return".into());
    }
    Ok(())
}

pub(crate) fn check_voice_requirement(level: Level, board: &Storyboard) -> Result<(), String> {
    if level.voiced() && board.scenes.iter().all(|scene| scene.narration().is_none()) {
        return Err(format!(
            "{} showcases need at least one narrated scene (SHOWCASE_LEVEL)",
            level.name()
        ));
    }
    Ok(())
}

/// An unreadable video only when the probe succeeded; else the probe failed and its last line says why.
/// Why a probe gave no duration: a resource refusal (build pool or memory admission) is named as
/// one, with its line; anything else is an unreadable video.
pub(crate) fn probe_failure(video: &std::path::Path, text: &str) -> String {
    let refused = ["resource admission:", "build pool busy", "retry later"];
    match text
        .lines()
        .map(str::trim)
        .find(|l| refused.iter().any(|r| l.contains(r)))
    {
        Some(line) => format!(
            "the video probe of {} was refused, not the video: {line}",
            video.display()
        ),
        None => format!("{} is not a readable video", video.display()),
    }
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Level {
    Low,
    Medium,
    High,
    Max,
}

impl Level {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "max" => Some(Self::Max),
            _ => None,
        }
    }
    /// Longest video in seconds; `None`: no video at this level.
    pub(crate) fn video_limit(self) -> Option<u32> {
        match self {
            Self::Low => None,
            Self::Medium => Some(60),
            Self::High => Some(120),
            Self::Max => Some(300),
        }
    }
    /// Whether the video needs a voice-over.
    pub(crate) fn voiced(self) -> bool {
        matches!(self, Self::High | Self::Max)
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Max => "max",
        }
    }
}
