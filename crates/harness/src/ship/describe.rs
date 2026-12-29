//! Preserve the author's Markdown, including any benchmark directives.
use crate::review::Report;
/// The probe of a video: duration in seconds and whether it has an audio stream,
/// from ffmpeg's banner (`make video-probe`).
pub(crate) fn parse_probe(output: &str) -> Option<(u32, bool)> {
    let first_input = output.split("Input #").nth(1)?;
    let first_input = first_input.split("Input #").next().unwrap_or(first_input);
    let duration = first_input
        .lines()
        .find(|line| line.trim_start().starts_with("Duration:"))?
        .split_once("Duration:")?
        .1
        .split(',')
        .next()?;
    let mut parts = duration.trim().split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let minutes: f64 = parts.next()?.parse().ok()?;
    let seconds: f64 = parts.next()?.parse().ok()?;
    let total = (hours * 3600.0 + minutes * 60.0 + seconds).ceil() as u32;
    let streams: Vec<&str> = output
        .lines()
        .filter(|line| line.trim_start().starts_with("Stream #"))
        .collect();
    streams
        .iter()
        .any(|line| line.contains(": Video:"))
        .then(|| (total, streams.iter().any(|line| line.contains(": Audio:"))))
}

fn attachment_urls(body: &str) -> Vec<String> {
    let mut urls = Vec::new();
    for line in body.lines() {
        let mut rest = line;
        while let Some(start) = rest.find("https://github.com/user-attachments/") {
            rest = &rest[start..];
            let end = rest.find([')', '>', ' ', '\"']).unwrap_or(rest.len());
            urls.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
    }
    urls
}

/// Move only the new attachment GitHub appended, leaving existing links untouched.
/// Preserve a concurrent edit or unexpected response as returned by GitHub.
pub(crate) fn place_video(before: &str, after: &str) -> String {
    let Some(appended) = after.strip_prefix(before.trim_end()) else {
        return after.to_owned();
    };
    let urls = attachment_urls(appended);
    let [url] = urls.as_slice() else {
        return after.to_owned();
    };
    let line = appended.trim();
    if line != url
        && !(line.starts_with("![") && line.ends_with(&format!("]({url})")) && !line.contains('\n'))
    {
        return after.to_owned();
    }
    let (body, review) = before
        .rsplit_once("\n### ✅ How\n")
        .map_or((before, String::new()), |(body, rest)| {
            (body, format!("### ✅ How\n{rest}"))
        });
    format!("{}\n\n🎬 Showcase:\n\n{url}\n\n{review}", body.trim_end())
}

pub(crate) fn footer(runtime: crate::agents::Runtime) -> String {
    match runtime {
        crate::agents::Runtime::Claude => {
            "🤖 Generated with [Claude Code](https://claude.com/claude-code)".to_owned()
        }
        other => format!("🤖 Generated with {} through `make ship`", other.label()),
    }
}

pub(crate) fn render(body: &str, report: &Report, runtime: crate::agents::Runtime) -> String {
    let mut out = body.trim_end().to_owned();
    out.push_str(&format!(
        "\n\n### ✅ How\n\n{}\n\n{}> {}\n\n## Adversarial review\n\n{}\n\n{}\n",
        report.headline(),
        report.provenance(),
        report.summary.trim().replace('\n', "\n> "),
        report.markdown(),
        footer(runtime)
    ));
    out
}
