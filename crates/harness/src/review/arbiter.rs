//! One strong session rules on all serious findings from a blind review.
//! An incomplete or ambiguous set of rulings cannot authorize a merge.
use super::{
    prompt::{Subject, fit, listing, read},
    protocol::{ARBITER, BEGIN, Cast, END, Finding, Status, Vote},
    session::{Ask, Strong, ask_checked},
};
use serde::Deserialize;
use std::path::Path;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Ruled {
    Upheld,
    Refuted,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ruling {
    id: String,
    ruling: Ruled,
    #[serde(default)]
    evidence: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rulings {
    rulings: Vec<Ruling>,
}

fn parse(text: &str, pending: &[&Finding]) -> Result<Vec<Ruling>, String> {
    let rulings = serde_json::from_str::<Rulings>(text)
        .map_err(|e| e.to_string())?
        .rulings;
    if rulings.len() != pending.len()
        || pending.iter().any(|f| {
            !rulings
                .iter()
                .any(|r| r.id == f.id && !r.evidence.trim().is_empty())
        })
    {
        return Err("give exactly one ruling with evidence for every listed finding".into());
    }
    Ok(rulings)
}

pub(super) fn prompt(
    root: &Path,
    subject: &Subject,
    pending: &[&Finding],
) -> Result<String, String> {
    let listing = listing(pending);
    let preamble = read(root, "gates/review/preamble.md")?;
    let arbiter = read(root, "gates/review/arbiter.md")?;
    fit(subject, |text| {
        format!(
            "{preamble}\n\n{arbiter}\n\n{text}\n## Serious findings\n\n{listing}## Your answer\n\nEnd your reply with exactly one JSON object between the markers, with one ruling per finding:\n\n{BEGIN}\n{{\"rulings\": [{{\"id\": \"<finding id>\", \"ruling\": \"<upheld|refuted>\", \"evidence\": \"<file:line and why>\"}}, <one per finding>]}}\n{END}\n"
        )
    })
}

pub(super) fn rule(
    root: &Path,
    subject: &Subject,
    findings: &mut [Finding],
    ask: &dyn Ask,
    failures: &mut Vec<String>,
) -> Result<(), String> {
    let pending: Vec<_> = findings
        .iter()
        .filter(|f| f.status == Status::Disputed)
        .collect();
    let prompt = prompt(root, subject, &pending)?;
    let answer = ask_checked(&Strong(ask), vec![prompt], |text| {
        parse(text, &pending).map(drop)
    })
    .pop()
    .unwrap_or_else(|| Err("no answer".into()))
    .and_then(|text| parse(&text, &pending));
    let rulings = match answer {
        Ok(rulings) => rulings,
        Err(error) => {
            failures.push(format!("verifier: {error}"));
            return Ok(());
        }
    };
    for ruling in rulings {
        let finding = findings
            .iter_mut()
            .find(|f| f.id == ruling.id)
            .ok_or_else(|| format!("unknown finding {}", ruling.id))?;
        let (vote, status) = match ruling.ruling {
            Ruled::Upheld => (Vote::Upheld, Status::Confirmed),
            Ruled::Refuted => (Vote::Refuted, Status::Refuted),
        };
        finding.votes.push(Cast {
            reviewer: ARBITER,
            round: 2,
            vote,
            evidence: ruling.evidence,
        });
        finding.status = status;
    }
    Ok(())
}
