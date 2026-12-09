//! Plans before code (docs/plans/README.md, #1544 step 4): `make plan
//! STORY=N` writes the plan of a Story into its issue body.
pub(crate) mod body;
pub(crate) mod check;
pub(crate) mod conform;
pub(crate) mod gh;
pub(crate) mod hold;
pub(crate) mod review;
pub(crate) mod story;
pub(crate) mod template;
#[cfg(test)]
mod tests;

use serde_json::Value;
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;

const TEMPLATE: &str = "docs/plans/TEMPLATE.md";
/// The template of an Experiment's plan.
const EXPERIMENT_TEMPLATE: &str = "docs/plans/EXPERIMENT.md";

/// The Story body with its plan: `plan` (an agent's text) or the template
/// filled in. A Story that has a plan keeps it unless `replace`.
pub(crate) fn create(
    story: &story::Story,
    plan: Option<&str>,
    template: &str,
    date: &str,
    replace: bool,
) -> Result<String> {
    if let Some(why) = story.refusal() {
        return Err(format!("make plan: {why}"));
    }
    let number = story.issue.number;
    if body::extract(&story.body).is_some() && !(replace && plan.is_some()) {
        return Err(format!(
            "make plan: #{number} already has a plan: edit it on GitHub, or replace it with PLAN_REPLACE=1 PLAN_FILE=<path>"
        ));
    }
    let text = plan.map_or_else(|| template::render(template, story, date), str::to_owned);
    Ok(body::embed(&story.body, &text))
}

/// `make plan STORY=N` (`PLAN_STORY` in the environment; `PLAN_FILE` is an
/// agent-written plan, `PLAN_REPLACE=1` lets it replace the old one).
pub(crate) fn create_command(root: &Path) -> Result<()> {
    if !crate::agents::main_session() {
        return Err(
            "make plan is the main session's: it reads a Story or Experiment and writes its plan"
                .into(),
        );
    }
    let number = std::env::var("PLAN_STORY")
        .ok()
        .and_then(|n| n.trim().trim_start_matches('#').parse::<u64>().ok())
        .filter(|n| *n > 0)
        .ok_or("make plan STORY=<number>")?;
    let (owner, name) = super::repository(root)?;
    let graphql = |query: &str, variables: &Value| super::graphql(root, query, variables);
    let story = story::read(&graphql, (&owner, &name), number)?;
    let path = if story.issue.kind == "Experiment" {
        EXPERIMENT_TEMPLATE
    } else {
        TEMPLATE
    };
    let template = std::fs::read_to_string(root.join(path)).map_err(|e| format!("{path}: {e}"))?;
    let date = crate::ship::compare::server::utc_date(std::time::SystemTime::now());
    let file = std::env::var("PLAN_FILE").ok().filter(|p| !p.is_empty());
    let plan = file
        .as_ref()
        .map(|p| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}")))
        .transpose()?;
    let replace = std::env::var("PLAN_REPLACE").as_deref() == Ok("1");
    let text = create(&story, plan.as_deref(), &template, &date, replace)?;
    gh::edit_body(&gh::real(root)?, number, &text)?;
    println!(
        "make plan: the plan of #{number} is in its body: {}\nfill every section, then make plan-review STORY={number}",
        story.issue.url
    );
    Ok(())
}

/// `make plan-check`: restates the success measure on every planned Story
/// whose Tasks are all done (the same sweep `make next` runs).
pub(crate) fn success_command(root: &Path) -> Result<()> {
    if !crate::agents::main_session() {
        return Err("make plan-check is the main session's: it comments on Stories".into());
    }
    let issues = super::tree::load(root, true)?;
    let done = conform::command(root, &issues)?;
    if done.is_empty() {
        println!("make plan-check: no planned Story has all its Tasks done and unchecked");
    }
    for number in done {
        println!("make plan-check: success measure restated on #{number}");
    }
    Ok(())
}
