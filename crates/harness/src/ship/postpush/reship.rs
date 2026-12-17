//! Read-only notices for armed pull requests before `make next` suggests new work.
use super::{Result, api, comments, short};
use std::path::Path;

const WAITING: &str = r#"query=query ListWaiting($owner:String!, $name:String!, $endCursor:String) {
  repository(owner:$owner, name:$name) {
    pullRequests(states:OPEN, baseRefName:"dev", first:50, after:$endCursor, orderBy:{field:CREATED_AT,direction:DESC}) {
      nodes {
        number title url headRefOid mergeable autoMergeRequest { enabledAt }
        comments(last:20) { totalCount nodes { body } }
      }
      pageInfo { hasNextPage endCursor }
    }
  }
}
"#;

pub(in crate::ship) fn print(root: &Path, repository: &str) -> Result<()> {
    let (owner, name) = repository
        .split_once('/')
        .ok_or("missing repository owner")?;
    let owner = format!("owner={owner}");
    let name = format!("name={name}");
    let fields = ["-f", WAITING, "-f", &owner, "-f", &name];
    let args = ["graphql", "--paginate", "--slurp"];
    let pages = api(root, &[&args[..], &fields].concat())?;
    for page in pages.as_array().ok_or("missing pull request pages")? {
        let pulls = page["data"]["repository"]["pullRequests"]["nodes"]
            .as_array()
            .ok_or("missing pull requests")?;
        for pull in pulls {
            if pull["autoMergeRequest"].is_null() {
                continue;
            }
            let number = pull["number"]
                .as_u64()
                .ok_or("pull request has no number")?;
            let head = pull["headRefOid"].as_str().ok_or("missing PR head")?;
            let title = pull["title"].as_str().unwrap_or("");
            let url = pull["url"].as_str().unwrap_or("");
            if pull["mergeable"] == "CONFLICTING" {
                println!("#{number} {title} — merge conflict with dev\n{url}");
            }
            // Both APIs list comments oldest first. Never truncate a long discussion.
            let notes = &pull["comments"];
            let nodes = notes["nodes"].as_array().ok_or("missing comments")?;
            let refusal = format!("`harness/review` was not carried to {}: ", short(head));
            let success = format!("`harness/review` was carried to {}: ", short(head));
            let relevant = |body: &str| body.starts_with(&refusal) || body.starts_with(&success);
            let mut latest = nodes
                .iter()
                .rev()
                .filter_map(|n| n["body"].as_str())
                .find(|body| relevant(body))
                .map(str::to_owned);
            if latest.is_none() && notes["totalCount"].as_u64() != Some(nodes.len() as u64) {
                latest = comments(root, repository, number)?
                    .into_iter()
                    .rev()
                    .map(|note| note.body)
                    .find(|body| relevant(body));
            }
            if let Some(reason) = latest
                .as_deref()
                .and_then(|body| body.strip_prefix(&refusal))
            {
                let reason = reason
                    .strip_suffix(". Ship again for a review of the change.")
                    .unwrap_or(reason);
                println!("#{number} {title} — reship: {reason}\n{url}");
            }
        }
    }
    Ok(())
}
