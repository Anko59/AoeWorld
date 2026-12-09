//! `make plan-review STORY=N` (docs/plans/README.md): the three-lens review
//! of the plan in a Story's body, its verdict posted on the Story, and on a pass
//! the label `plan-passed` that makes the Story's Tasks ready.
use super::{
    body, check,
    gh::{self, Gh},
    hold, story,
};
use crate::review::plans::{Subject, Verdict};
use serde_json::Value;
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// Everything before the reviewers run: the Story is open, not vetoed, and
/// its body holds a plan that passes the check. Returns the plan text.
pub(crate) fn prepare(story: &story::Story) -> Result<String> {
    let number = story.issue.number;
    if let Some(why) = story.refusal() {
        return Err(why);
    }
    if story.issue.labels.iter().any(|l| l == hold::VETOED) {
        return Err(format!(
            "the owner vetoed the plan of #{number} (label {}): nothing was reviewed",
            hold::VETOED
        ));
    }
    let text = body::extract(&story.body)
        .ok_or(format!("#{number} has no plan: make plan STORY={number}"))?;
    let problems = if story.issue.kind == "Experiment" {
        check::check_experiment(&text)
    } else {
        check::check(&text)
    };
    if !problems.is_empty() {
        return Err(format!(
            "the plan of #{number} is not ready for review:\n- {}",
            problems.join("\n- ")
        ));
    }
    Ok(text)
}

/// Posts the verdict on the Story and moves its label.
pub(crate) fn publish(
    gh: Gh<'_>,
    number: u64,
    text: &str,
    verdict: &Verdict,
    has_label: bool,
) -> Result<()> {
    let pass = verdict.passes();
    let mut body = verdict.markdown(&format!("the plan of #{number}"));
    body.push_str(&format!("\n{}\n", hold::marker(&body::hash(text), pass)));
    if pass {
        body.push_str(if verdict.experiment {
            "\nThe Experiment is ready for `make experiment`. The owner can veto with the label `plan-vetoed`.\n"
        } else {
            "\nThe Tasks of this Story are ready for `make next`. The owner can veto with the label `plan-vetoed`.\n"
        });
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

/// `make plan-review STORY=N` (`PLAN_STORY` in the environment).
pub(crate) fn command(root: &Path) -> Result<()> {
    if !crate::agents::main_session() {
        return Err(
            "make plan-review is the main session's: it comments on a Story and labels it".into(),
        );
    }
    let number = std::env::var("PLAN_STORY")
        .ok()
        .and_then(|n| n.trim().trim_start_matches('#').parse::<u64>().ok())
        .filter(|n| *n > 0)
        .ok_or("make plan-review STORY=<number>")?;
    let (owner, name) = super::super::repository(root)?;
    let graphql = |query: &str, variables: &Value| super::super::graphql(root, query, variables);
    let story = story::read(&graphql, (&owner, &name), number)?;
    let text = prepare(&story)?;
    let runtime = match std::env::var("REVIEW_RUNTIME")
        .ok()
        .filter(|v| !v.is_empty())
    {
        Some(name) => clap::ValueEnum::from_str(&name, true)
            .map_err(|_| format!("REVIEW_RUNTIME={name}: use claude, codex, dsh or pi"))?,
        None => crate::agents::Runtime::Claude,
    };
    let label = format!("the plan of #{number}");
    let subject = Subject {
        path: label.clone(),
        plan: text.clone(),
        story: format!(
            "#{number} {}\n\n{}",
            story.issue.title,
            body::without(&story.body)
        ),
        experiment: story.issue.kind == "Experiment",
    };
    let verdict =
        crate::review::plans::review(root, runtime, &subject).map_err(|e| e.to_string())?;
    println!("{}", verdict.markdown(&label));
    let gh = gh::real(root)?;
    let labelled = story.issue.labels.iter().any(|l| l == hold::PASSED);
    publish(&gh, number, &text, &verdict, labelled)?;
    if verdict.passes() {
        println!("make plan-review: passed; #{number} is ready");
        Ok(())
    } else {
        Err(format!(
            "make plan-review: #{number}'s plan did not pass (every lens needs {}/10 and no blocking finding)",
            crate::review::plans::PASS_GRADE
        ))
    }
}
