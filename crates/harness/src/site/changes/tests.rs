use super::{notes, stills, text};
use crate::site::{collect::Reader, guard, store::Row};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeSet, fs};

const ID: &str = "5a35f893-cb6c-4582-8553-426ce643543b";
const OTHER: &str = "191b2aa9-f27b-4f34-8fa4-b7548151439c";

fn store(id: &str) -> String {
    format!("{}{id}", text::STORE)
}

/// The template of `make ship`, with a video in its What.
fn template() -> String {
    format!(
        "<!-- level: medium -->\r\n# 🧑 For humans\r\n\r\n### 🎯 Why\r\n\r\n> \"Walls should fit\" (#2528)\r\n\r\n\
         ### 🛠️ What\r\n\r\nA wall lays `what fits`.\r\nA gate **turns**.\r\n\r\n🎬 Showcase:\r\n\r\n{}\r\n\r\n\
         ### ✅ How\r\n\r\n**Closing review: 10/10**\r\n\r\n---\r\n\r\n# 🤖 For AI\r\n\r\nEvidence\r\n",
        store(ID)
    )
}

fn row(title: &str, body: &str, files: &[&str]) -> Row {
    let files: Vec<String> = files.iter().map(|f| (*f).to_owned()).collect();
    let pull =
        json!({"number": 7, "title": title, "merged_at": "2026-12-24T14:49:33Z", "body": body});
    notes::row(&pull, &files).unwrap()
}

#[test]
fn the_template_gives_its_why_and_what_and_none_of_the_evidence() {
    let story = text::story(&text::human(&template()));
    assert_eq!(story.why, "<p>&quot;Walls should fit&quot; (#2528)</p>");
    assert_eq!(
        story.what,
        "<p>A wall lays <code>what fits</code>. A gate <b>turns</b>.</p>"
    );
    assert_eq!(story.other, "");
}

#[test]
fn the_change_leads_and_its_reason_opens_on_demand() {
    let html = super::entry(&row("Walls", &template(), &[]), &BTreeSet::new());
    let (main, more) = html.split_once("<details><summary>Why</summary>").unwrap();
    assert!(main.contains("A wall lays") && !main.contains("Walls should fit"));
    assert!(more.contains("Walls should fit"));
}

#[test]
fn older_descriptions_show_the_part_they_have_and_no_empty_heading() {
    let none = BTreeSet::new();
    let only_what = row(
        "Old",
        "## Implemented\n- One\n- Two\n\n## Checks\n- `make`",
        &[],
    );
    let html = super::entry(&only_what, &none);
    assert!(
        html.contains("<p><b>What</b></p><ul><li>One</li><li>Two</li></ul>"),
        "{html}"
    );
    assert!(!html.contains("Why") && !html.contains("make"), "{html}");
    let empty_why = row("Old", "### Why\n\n### What\nDone", &[]);
    assert!(!super::entry(&empty_why, &none).contains("Why"));
    let bump = row(
        "Bump x",
        "Bumps [x](https://x.example/a) from 1 to 2.\n\n<details>",
        &[],
    );
    let html = super::entry(&bump, &none);
    assert!(
        html.contains("</small><p>Bumps x from 1 to 2.</p></article>"),
        "{html}"
    );
    let nothing = super::entry(&row("Bare", "", &[]), &none);
    assert!(nothing.ends_with("</small></article>"), "{nothing}");
}

#[test]
fn a_long_description_of_another_shape_is_cut_between_paragraphs() {
    let long = format!("{}\n\n{}\n\nlast", "a ".repeat(200), "b ".repeat(200));
    let story = text::story(&text::human(&long));
    assert!(story.other.ends_with("b …</p>"), "{}", story.other);
}

#[test]
fn everything_of_a_description_is_escaped() {
    let hostile = "### Why\n<script>alert(1)</script> \" onload=x\n\n### What\n\
        [<img src=x onerror=y>](javascript:alert(1)) `<b>` **<i>** https://evil.example/\"><script>\n\
        - <a href=\"https://evil.example\">x</a>";
    let mut entry = row("<script>\"title\"</script>", hostile, &[]);
    entry.insert("merged_at".into(), json!("\"><script>"));
    entry.insert("area".into(), json!("\"><script>"));
    let html = super::entry(&entry, &BTreeSet::new());
    for tag in [
        "<script",
        "<img",
        "<i>",
        "<a href=\"https://evil",
        "\" onload",
    ] {
        assert!(!html.contains(tag), "{tag}: {html}");
    }
    assert!(!html.contains("javascript:"), "{html}");
    assert!(
        html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
        "{html}"
    );
}

#[test]
fn media_come_only_from_the_attachment_store() {
    let body = format!(
        "🎬 **Before vs after, 51 s:**\n\n{}\n\n<img src=\"{}\">\n![x](https://evil.example/a.png)\n\
         https://github.com/user-attachments/assets/../../evil/evil/evil/evil/evil\n{}",
        store(ID),
        store(OTHER),
        store(ID),
    );
    let media = text::media(&body);
    assert_eq!(media.len(), 2, "each once: {media:?}");
    assert_eq!(media[0].caption, "Before vs after, 51 s");
    assert!(!media[0].picture && media[1].picture);
    let shot = text::media(&format!("![wood before after]({})", store(ID)));
    assert!(shot[0].picture);
    assert_eq!(shot[0].caption, "wood before after");
    // A stored row is checked again when the page is built.
    let mut entry = row("x", &body, &[]);
    entry.insert(
        "media".into(),
        json!([{"id": "x\" onerror=\"y"}, {"id": "../../../evil"}, {"id": ID, "caption": "<b>"}]),
    );
    let html = super::entry(&entry, &BTreeSet::from([ID.to_owned()]));
    assert_eq!(html.matches("class=\"film\"").count(), 1, "{html}");
    assert!(
        !html.contains("evil") && !html.contains("onerror"),
        "{html}"
    );
    assert!(html.contains("<small>&lt;b&gt;</small>"), "{html}");
}

#[test]
fn a_film_is_a_still_picture_until_it_is_played() {
    let entry = row("Walls", &template(), &["crates/simulation/src/wall.rs"]);
    let html = super::entry(&entry, &BTreeSet::from([ID.to_owned()]));
    assert!(html.contains("data-area=\"game\" data-film"), "{html}");
    let film = format!(
        "<video controls playsinline preload=\"none\" poster=\"stills/{ID}.webp\" src=\"{}\">",
        store(ID)
    );
    assert!(html.contains(&film), "{html}");
    assert!(
        html.contains("<p><b>What</b> A wall") && !html.contains("Showcase"),
        "{html}"
    );
    let bare = super::entry(&entry, &BTreeSet::new());
    assert!(
        !bare.contains("poster") && bare.contains("preload=\"none\""),
        "{bare}"
    );
}

#[test]
fn addresses_and_marks_read_as_words() {
    for (said, read) in [
        ("see https://github.com/o/r/issues/388 .", "see #388 ."),
        ("[#20](https://github.com/o/r/issues/20): on", "#20: on"),
        ("at https://example.org/a/b)", "at example.org)"),
        (
            "Follows https://github.com/o/r/pull/25, part of https://github.com/o/r/issues/4.",
            "Follows #25, part of #4.",
        ),
        ("*\"I want it\"* said", "&quot;I want it&quot; said"),
        ("2 * 3 and a ` b", "2 * 3 and a ` b"),
    ] {
        assert_eq!(text::inline(said), read);
    }
}

#[test]
fn tests_tools_and_documents_are_no_change_of_the_game() {
    for path in [
        "crates/simulation/src/game_world/economy/wall.rs",
        "web/navigation/view.js",
        "ai/aoe_ai/play/army.py",
    ] {
        assert!(notes::is_game(path), "{path}");
    }
    for path in [
        "crates/simulation/tests/economy.rs",
        "crates/client/src/scene/tests.rs",
        "crates/harness/src/main.rs",
        "ai/league/league.py",
        "web/dev/probe.js",
        "docs/site.md",
        "Makefile",
    ] {
        assert!(!notes::is_game(path), "{path}");
    }
}

#[test]
fn a_collection_reads_all_first_and_then_only_what_changed() {
    let pull = |number: u64, updated: &str, merged: Option<&str>, sha: &str| {
        json!({"number": number, "title": "t", "body": "b", "updated_at": updated,
            "merged_at": merged, "merge_commit_sha": sha})
    };
    let asked = RefCell::new(Vec::new());
    let reader = Reader {
        repository: "o/r".into(),
        json: Box::new(|path| {
            asked.borrow_mut().push(path.to_owned());
            Ok(if path.contains("/files") {
                json!([{"filename": "web/play.html"}])
            } else {
                json!([
                    pull(
                        9,
                        "2026-12-24T10:00:00Z",
                        Some("2026-12-24T10:00:00Z"),
                        "here"
                    ),
                    pull(8, "2026-12-24T09:00:00Z", None, "closed"),
                    pull(
                        3,
                        "2026-09-20T00:00:00Z",
                        Some("2026-09-19T00:00:00Z"),
                        "gone"
                    ),
                ])
            })
        }),
        bytes: Box::new(|_| Err("no bytes".into())),
        git: Box::new(|args| {
            if args.last() == Some(&"here") {
                Ok("docs/site.md\n".into())
            } else {
                Err("bad object".into())
            }
        }),
    };
    let numbers = |rows: &[Row]| -> Vec<(Value, Value)> {
        rows.iter()
            .map(|r| (r["number"].clone(), r["area"].clone()))
            .collect()
    };
    let all = notes::rows(&reader, &[]).unwrap();
    assert_eq!(
        numbers(&all),
        vec![(json!(9), json!("tools")), (json!(3), json!("game"))]
    );
    let next = notes::rows(&reader, &all).unwrap();
    assert_eq!(numbers(&next), vec![(json!(9), json!("tools"))]);
    assert!(asked.borrow().iter().all(|path| !path.contains("base=")));
}

#[test]
fn stills_are_wanted_for_videos_of_the_newest_entries_first() {
    let with = |id: &str, picture: bool| -> Row {
        json!({"media": [{"id": id, "picture": picture}]})
            .as_object()
            .cloned()
            .unwrap()
    };
    let rows = [
        with(ID, false),
        with(OTHER, false),
        with("not-an-id", false),
    ];
    let none = BTreeSet::new();
    assert_eq!(stills::missing(&rows, &none), vec![OTHER, ID]);
    assert_eq!(
        stills::missing(&rows, &BTreeSet::from([OTHER.to_owned()])),
        vec![ID]
    );
    assert!(stills::missing(&[with(ID, true)], &none).is_empty());
}

#[test]
fn the_page_holds_the_newest_and_fragments_the_rest_and_all_may_be_published() {
    let dir = tempfile::tempdir().unwrap();
    let (data, out) = (dir.path().join("data"), dir.path().join("out"));
    fs::create_dir_all(data.join("data/stills")).unwrap();
    let still = b"RIFF\0\0\0\0WEBPVP8 ";
    fs::write(data.join(format!("data/stills/{ID}.webp")), still).unwrap();
    fs::write(data.join("data/stills/other.webp"), still).unwrap();
    let rows: Vec<Row> = (1..=205)
        .map(|number| {
            let mut entry = row("t", &template(), &[]);
            entry.insert("number".into(), json!(number));
            entry
        })
        .collect();
    let stills = super::stored(&data);
    assert_eq!(stills.len(), 1);
    super::write(&rows, &stills, &data, &out).unwrap();
    let page = super::body(&rows, &stills);
    assert!(page.contains("data-parts=\"3\"") && page.contains("205 merged pull requests"));
    assert!(page.contains("id=\"pr-205\"") && page.contains("id=\"pr-194\""));
    assert!(!page.contains("id=\"pr-193\""));
    let part = |n: u32| fs::read_to_string(out.join(format!("changes/{n}.html"))).unwrap();
    assert!(
        part(0).starts_with("<article class=\"entry\" id=\"pr-100\"")
            && part(0).contains("id=\"pr-1\"")
    );
    assert_eq!(part(2).matches("<article").count(), 5);
    assert_eq!(guard::check(&out), Vec::<String>::new());
    // A still picture is a small WebP and nothing else.
    fs::write(out.join(format!("stills/{ID}.webp")), "<script>").unwrap();
    fs::write(out.join("stills/map.webp"), still).unwrap();
    fs::write(out.join("changes/a.html"), "").unwrap();
    assert_eq!(guard::check(&out).len(), 3);
}

#[test]
fn a_title_loses_tool_marks_and_issue_numbers() {
    let none = BTreeSet::new();
    let html = |title: &str| super::entry(&row(title, "", &[]), &none);
    assert!(html("build(deps): bump x").contains("<h3>Bump x</h3>"));
    assert!(html("map: restore fords").contains("<h3>map: restore fords</h3>"));
    assert!(
        html("Rival land stands out (#1584) (#2320)").contains("<h3>Rival land stands out</h3>")
    );
    assert!(html("Walls (part 2)").contains("<h3>Walls (part 2)</h3>"));
}

#[test]
fn a_picture_from_elsewhere_leaves_no_trace() {
    let badge = "[![score](https://evil.example/badge)](https://evil.example/about)";
    assert_eq!(text::inline(&format!("Bumps x. {badge}")), "Bumps x. ");
}
