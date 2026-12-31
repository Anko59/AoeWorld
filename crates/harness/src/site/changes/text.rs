//! The part of a pull request description a person reads: its why, its what
//! and its videos. Descriptions had other shapes before the two-part template
//! (docs/shipping.md), so a missing part is left out, never guessed. Everything
//! becomes HTML here, escaped, with no link and no media address of its own.
use crate::ci_report::format::escape;

/// GitHub's attachment store, the only place media may come from.
pub(crate) const STORE: &str = "https://github.com/user-attachments/assets/";

/// A description of another shape is cut after the block that passes this length.
const LONG: usize = 700;

#[derive(Debug, PartialEq)]
pub(crate) struct Media {
    /// The attachment's id in [`STORE`]; the page builds the address from it.
    pub(crate) id: String,
    pub(crate) caption: String,
    pub(crate) picture: bool,
}

/// Whether `id` is an attachment id: 36 lower-case hex digits and dashes.
pub(crate) fn is_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        })
}

/// The first attachment address in `line`: its id and where it stands.
fn attachment(line: &str) -> Option<(&str, std::ops::Range<usize>)> {
    let start = line.find(STORE)?;
    let from = start + STORE.len();
    let id = line.get(from..from + 36)?;
    is_id(id).then_some((id, start..from + 36))
}

/// `body` without carriage returns and HTML comments.
fn clean(body: &str) -> String {
    let body = body.replace('\r', "");
    let mut out = String::new();
    let mut rest = body.as_str();
    while let Some((before, after)) = rest.split_once("<!--") {
        out.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, after)| after);
    }
    out + rest
}

/// The words of a heading line in lower case, without its marks and emoji.
fn heading(line: &str) -> Option<String> {
    let text = line.trim_start_matches('#');
    if text.len() == line.len() || !text.starts_with(' ') {
        return None;
    }
    let words = text.trim_matches(|c: char| !c.is_alphanumeric());
    Some(words.to_lowercase())
}

/// A caption line (`🎬 Showcase:`) without its marks; the bare word says nothing.
fn caption(line: &str) -> String {
    let text = line.replace("🎬", "").replace("**", "");
    let text = text.trim();
    let text = text.strip_prefix("Showcase").unwrap_or(text);
    text.trim_matches([':', ' ', '.', '—']).to_owned()
}

/// Every video and picture of the description, in order, each once.
pub(crate) fn media(body: &str) -> Vec<Media> {
    let mut found: Vec<Media> = Vec::new();
    let mut said = String::new();
    for line in clean(body).lines().map(str::trim) {
        if line.starts_with("🎬") {
            said = caption(line.split(STORE).next().unwrap_or(line));
        } else if !line.is_empty() && attachment(line).is_none() {
            said.clear();
        }
        let mut rest = line;
        while let Some((id, at)) = attachment(rest) {
            if found.iter().all(|m| m.id != id) {
                let before = &rest[..at.start];
                let named = before
                    .rsplit_once("![")
                    .and_then(|(_, n)| n.strip_suffix("]("));
                if said.is_empty() {
                    said = named.unwrap_or("").to_owned();
                }
                found.push(Media {
                    id: id.to_owned(),
                    caption: std::mem::take(&mut said),
                    picture: before.contains("<img") || before.contains("!["),
                });
            }
            rest = &rest[at.end..];
        }
    }
    found
}

/// The part before the evidence: it ends at the "How", at the part for
/// agents, at a review, or at a rule.
pub(crate) fn human(body: &str) -> String {
    let mut out = String::new();
    let mut spoken = false;
    for line in clean(body).lines() {
        let title = heading(line);
        let ends = |t: &String| t == "how" || t == "for ai" || t.starts_with("adversarial review");
        if title.as_ref().is_some_and(ends) || (spoken && line.trim() == "---") {
            break;
        }
        spoken |= title.is_none() && !line.trim().is_empty();
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_owned()
}

/// What an entry says, as HTML; an empty part is not shown.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Story {
    pub(crate) why: String,
    pub(crate) what: String,
    /// The start of a description without either part.
    pub(crate) other: String,
}

/// Reads the parts of [`human`].
pub(crate) fn story(human: &str) -> Story {
    const WHY: [&str; 3] = ["why", "motivation", "problem"];
    const WHAT: [&str; 7] = [
        "what",
        "summary",
        "implemented",
        "implementation",
        "actual implementation",
        "changes",
        "fix",
    ];
    let mut sections = vec![(String::new(), String::new())];
    for line in human.lines() {
        if let Some(title) = heading(line) {
            sections.push((title, String::new()));
        } else if let Some((_, text)) = sections.last_mut() {
            text.push_str(line);
            text.push('\n');
        }
    }
    let part = |names: &[&str]| {
        sections
            .iter()
            .filter(|(title, _)| names.contains(&title.as_str()))
            .map(|(title, text)| {
                // The template's own parts are short by rule and shown whole.
                let whole = title == "why" || title == "what";
                blocks(text, if whole { usize::MAX } else { LONG })
            })
            .find(|html| !html.is_empty())
            .unwrap_or_default()
    };
    let mut story = Story {
        why: part(&WHY),
        what: part(&WHAT),
        other: String::new(),
    };
    if story.why.is_empty() && story.what.is_empty() {
        story.other = sections
            .iter()
            .map(|(_, text)| blocks(text, LONG))
            .find(|html| !html.is_empty())
            .unwrap_or_default();
    }
    story
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Quote,
    Item,
}

/// Paragraphs, quotes and lists; tables, code fences, raw HTML lines, video
/// captions and attachment addresses are left out.
fn blocks(text: &str, limit: usize) -> String {
    let mut found: Vec<(Kind, String)> = Vec::new();
    let (mut open, mut fenced) = (false, false);
    for line in text.lines().map(str::trim) {
        if line.starts_with("```") {
            fenced = !fenced;
        }
        let markup = line.starts_with('<') && line.ends_with('>');
        if line.is_empty() || fenced || line.starts_with("```") || line.starts_with('|') || markup {
            open = false;
            continue;
        }
        let mut line = line.to_owned();
        while let Some((_, at)) = attachment(&line) {
            line.replace_range(at, "");
        }
        if line.starts_with("🎬") || !line.contains(char::is_alphanumeric) {
            open = false;
            continue;
        }
        let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
        let (kind, words) = if let Some(quoted) = line.strip_prefix('>') {
            (Kind::Quote, quoted)
        } else if let Some(item) = line.strip_prefix("- ").or(line.strip_prefix("* ")) {
            (Kind::Item, item)
        } else if let Some(item) = digits.strip_prefix(". ").filter(|_| digits != line) {
            (Kind::Item, item)
        } else {
            (Kind::Text, line.as_str())
        };
        let words = words.trim();
        match found.last_mut() {
            // A line under a quote or an item without a mark of its own goes on with it.
            Some((last, said))
                if open && kind != Kind::Item && (*last == kind || kind == Kind::Text) =>
            {
                said.push(' ');
                said.push_str(words);
            }
            _ => found.push((kind, words.to_owned())),
        }
        open = true;
    }
    let (mut html, mut length, mut list) = (String::new(), 0, false);
    let last = found.len();
    for (index, (kind, words)) in found.into_iter().enumerate() {
        if list != (kind == Kind::Item) {
            html.push_str(if list { "</ul>" } else { "<ul>" });
            list = !list;
        }
        length += words.len();
        let cut = length > limit && index + 1 < last;
        let words = inline(&words) + if cut { " …" } else { "" };
        html.push_str(&match kind {
            Kind::Text | Kind::Quote => format!("<p>{words}</p>"),
            Kind::Item => format!("<li>{words}</li>"),
        });
        if cut {
            break;
        }
    }
    if list {
        html.push_str("</ul>");
    }
    html
}

/// A web address as a reader says it: `#12` for an issue or a pull request, else its host.
fn spoken(url: &str) -> String {
    let path = url.trim_start_matches("https://");
    let number = path.rsplit('/').next().unwrap_or("");
    let number = number.split(['#', '?']).next().unwrap_or("");
    let numbered = path.contains("/issues/") || path.contains("/pull/");
    if numbered && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
        return format!("#{number}");
    }
    path.split('/').next().unwrap_or("").to_owned()
}

/// What follows a picture at the start of `text`, such as a badge, with the link around it.
fn past_picture(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('[').unwrap_or(text);
    let (_, target) = inner.strip_prefix("![")?.split_once("](")?;
    let (_, after) = target.split_once(')')?;
    if inner.len() == text.len() {
        return Some(after);
    }
    Some(after.strip_prefix("](")?.split_once(')')?.1)
}

/// Bold, code and the words of links, without pictures; everything else is escaped text.
pub(crate) fn inline(text: &str) -> String {
    let mut html = String::new();
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        let between = |open: &str, close: &str| -> Option<(String, usize)> {
            let inner = rest.strip_prefix(open)?;
            let end = inner.find(close).filter(|end| *end > 0)?;
            Some((inner[..end].to_owned(), open.len() + end + close.len()))
        };
        if let Some((code, end)) = between("`", "`") {
            html.push_str(&format!("<code>{}</code>", escape(&code)));
            rest = &rest[end..];
        } else if let Some((bold, end)) = between("**", "**") {
            html.push_str(&format!("<b>{}</b>", inline(&bold)));
            rest = &rest[end..];
        } else if let Some(after) = past_picture(rest) {
            rest = after;
        } else if let Some((words, end)) = between("[", "](")
            && let Some(close) = rest[end..].find(')')
        {
            html.push_str(&inline(&words));
            rest = &rest[end + close + 1..];
        } else if rest.starts_with("https://") {
            let end = rest
                .find(|c: char| c.is_whitespace() || ")>]\"'".contains(c))
                .unwrap_or(rest.len());
            // The full stop or comma of the sentence is not part of the address.
            let end = rest[..end]
                .trim_end_matches(['.', ',', ';', ':', '!', '?'])
                .len();
            html.push_str(&escape(&spoken(&rest[..end])));
            rest = &rest[end..];
        } else {
            let end = next.len_utf8();
            // A star is emphasis unless spaces stand on both sides of it.
            let sign = html.ends_with(' ') && rest[end..].starts_with(' ');
            if next != '*' || sign {
                html.push_str(&escape(&rest[..end]));
            }
            rest = &rest[end..];
        }
    }
    html
}
