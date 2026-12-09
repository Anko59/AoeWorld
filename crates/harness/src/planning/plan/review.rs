//! `make plan-review PLAN=docs/plans/<file>.md` (docs/plans/README.md): the
//! three-lens review of a plan, its verdict posted on the Story, and on a pass
//! the label `plan-passed` that makes the Story's Tasks ready.
use super::{
    check,
    gh::{self, Gh},
    hold, story,
};
use crate::review::plans::{Subject, Verdict};
use serde_json::Value;
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// Everything before the reviewers run: the file is a plan of an open Story
/// that is not vetoed. Returns the Story number.
pub(crate) fn prepare(path: &str, text: &str, story: &story::Story) -> Result<u64> {
    let number = check::story_of(path)
        .ok_or(format!("{path}: the name must be <story number>-<slug>.md"))?;
    if !path.starts_with("docs/plans/")
        || path.contains("..")
        || path["docs/plans/".len()..].contains('/')
    {
        return Err(format!("{path}: a plan is a file directly in docs/plans/"));
    }
    if story.issue.number != number {
        return Err(format!(
            "{path} is the plan of #{number}, not #{}",
            story.issue.number
        ));
    }
    if let Some(why) = story.refusal() {
        return Err(why);
    }
    if story.issue.labels.iter().any(|l| l == hold::VETOED) {
        return Err(format!(
            "the owner vetoed the plan of #{number} (label {}): nothing was reviewed",
            hold::VETOED
        ));
    }
    let problems = check::check(text);
    if !problems.is_empty() {
        return Err(format!(
            "{path} is not ready for review:\n- {}",
            problems.join("\n- ")
        ));
    }
    Ok(number)
}

/// Posts the verdict on the Story and moves its label.
pub(crate) fn publish(
    gh: Gh<'_>,
    number: u64,
    path: &str,
    text: &str,
    verdict: &Verdict,
    has_label: bool,
) -> Result<()> {
    let pass = verdict.passes();
    let fingerprint = &blake3::hash(text.as_bytes()).to_hex()[..16];
    let mut body = verdict.markdown(path);
    body.push_str(&format!(
        "\n<!-- aoe-plan-review: {fingerprint} {} -->\n",
        if pass { "pass" } else { "fail" }
    ));
    if pass {
        body.push_str("\nThe Tasks of this Story are ready for `make next`. The owner can veto with the label `plan-vetoed`.\n");
    }
    gh::comment(gh, number, &body)?;
    if pass {
        gh::add_label(gh, number, hold::PASSED, "0E8A16")?;
    } else {
        // A plan edited into a failing one no longer stands. A failed call is
        // an error: the Tasks must not stay ready unnoticed.
        if has_label {
            gh(
                &[
                    "issue",
                    "edit",
                    &number.to_string(),
                    "--remove-label",
                    hold::PASSED,
                ],
                None,
            )?;
        }
    }
    Ok(())
}

/// `make plan-review PLAN=<file>` (`PLAN_FILE` in the environment).
pub(crate) fn command(root: &Path) -> Result<()> {
    if !crate::agents::main_session() {
        return Err(
            "make plan-review is the main session's: it comments on a Story and labels it".into(),
        );
    }
    let path = std::env::var("PLAN_FILE")
        .ok()
        .filter(|p| !p.is_empty())
        .ok_or("make plan-review PLAN=docs/plans/<file>.md")?;
    let text = std::fs::read_to_string(root.join(&path)).map_err(|e| format!("{path}: {e}"))?;
    let (owner, name) = super::super::repository(root)?;
    let graphql = |query: &str, variables: &Value| super::super::graphql(root, query, variables);
    let number = check::story_of(&path)
        .ok_or(format!("{path}: the name must be <story number>-<slug>.md"))?;
    let story = story::read(&graphql, (&owner, &name), number)?;
    prepare(&path, &text, &story)?;
    let runtime = match std::env::var("REVIEW_RUNTIME")
        .ok()
        .filter(|v| !v.is_empty())
    {
        Some(name) => clap::ValueEnum::from_str(&name, true)
            .map_err(|_| format!("REVIEW_RUNTIME={name}: use claude, codex, dsh or pi"))?,
        None => crate::agents::Runtime::Claude,
    };
    let subject = Subject {
        path: path.clone(),
        plan: text.clone(),
        story: format!("#{number} {}\n\n{}", story.issue.title, story.body),
    };
    let verdict =
        crate::review::plans::review(root, runtime, &subject).map_err(|e| e.to_string())?;
    println!("{}", verdict.markdown(&path));
    let gh = gh::real(root)?;
    let labelled = story.issue.labels.iter().any(|l| l == hold::PASSED);
    publish(&gh, number, &path, &text, &verdict, labelled)?;
    if verdict.passes() {
        println!("make plan-review: passed; #{number}'s Tasks are ready");
        Ok(())
    } else {
        Err(format!(
            "make plan-review: #{number}'s plan did not pass (every lens needs {}/10 and no blocking finding)",
            crate::review::plans::PASS_GRADE
        ))
    }
}
