//! Plans before code (docs/plans/README.md, #1544 step 4): `make plan
//! STORY=N` opens the plan file of a Story from the template.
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

const DIR: &str = "docs/plans";

/// The name and text of the plan file for `story`, from `template`.
pub(crate) fn create(story: &story::Story, template: &str, date: &str) -> Result<(String, String)> {
    if let Some(why) = story.refusal() {
        return Err(format!("make plan: {why}"));
    }
    Ok((
        template::file_name(story.issue.number, &story.issue.title),
        template::render(template, story, date),
    ))
}

/// `make plan STORY=N` (`PLAN_STORY` in the environment).
pub(crate) fn create_command(root: &Path) -> Result<()> {
    if !crate::agents::main_session() {
        return Err("make plan is the main session's: it reads a Story and writes its plan".into());
    }
    let number = std::env::var("PLAN_STORY")
        .ok()
        .and_then(|n| n.trim().trim_start_matches('#').parse::<u64>().ok())
        .filter(|n| *n > 0)
        .ok_or("make plan STORY=<number>")?;
    let (owner, name) = super::repository(root)?;
    let graphql = |query: &str, variables: &Value| super::graphql(root, query, variables);
    let story = story::read(&graphql, (&owner, &name), number)?;
    let directory = root.join(DIR);
    let template = std::fs::read_to_string(directory.join("TEMPLATE.md"))
        .map_err(|e| format!("{DIR}/TEMPLATE.md: {e}"))?;
    let date = crate::ship::compare::server::utc_date(std::time::SystemTime::now());
    let (file, text) = create(&story, &template, &date)?;
    let prefix = format!("{number}-");
    if let Some(existing) = std::fs::read_dir(&directory)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .find(|n| n.starts_with(&prefix) && n.ends_with(".md"))
    {
        return Err(format!(
            "make plan: {DIR}/{existing} already holds the plan of #{number}"
        ));
    }
    std::fs::write(directory.join(&file), text).map_err(|e| e.to_string())?;
    println!(
        "make plan: {DIR}/{file}\nfill every section, then make plan-review PLAN={DIR}/{file}"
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
