//! The tier a pull request runs: `AOE_E2E_SCOPE`, the `scopes.e2e` object the `select` job wrote
//! (`docs/ci-selection.md`). A narrowed scope keeps the tests of its spec files and drops the rest
//! from the shard plan; the full scope, or no scope, keeps every test.
use super::shard::Shard;
use crate::gates::select::{E2eScope, E2eTier};

type Result<T> = std::result::Result<T, String>;

/// The scope named by `AOE_E2E_SCOPE`; absent or empty means the whole suite.
pub(super) fn from_env() -> Result<Option<E2eScope>> {
    match std::env::var("AOE_E2E_SCOPE").unwrap_or_default().trim() {
        "" => Ok(None),
        text => serde_json::from_str(text)
            .map(Some)
            .map_err(|error| format!("AOE_E2E_SCOPE is not an e2e scope: {error}")),
    }
}

/// A scope fits the run it is given to: the same number of shards, and a narrowed scope needs a
/// shard (an unsharded run has no test list to narrow).
pub(super) fn check(
    scope: Option<&E2eScope>,
    specs: &[String],
    shard: Option<Shard>,
) -> Result<()> {
    let Some(scope) = scope else { return Ok(()) };
    if !specs.is_empty() {
        return Err("AOE_E2E_SCOPE and AOE_E2E_SPECS both select tests; unset one".into());
    }
    match shard {
        Some(shard) if shard.count != scope.count => Err(format!(
            "AOE_E2E_SHARD {shard} splits the suite in {} but the scope says {}: the workflow and the selection disagree",
            shard.count, scope.count
        )),
        None if scope.tier != E2eTier::Full => {
            Err("a narrowed AOE_E2E_SCOPE needs AOE_E2E_SHARD".into())
        }
        _ => Ok(()),
    }
}

/// The test of a `[project] › file › title` name has this file, from `browser/tests`.
fn file_of(test: &str) -> Option<&str> {
    test.split(" › ").nth(1)
}

/// The tests a scope runs: those of its spec files. A spec file with no test is an error: the
/// selection and the checkout disagree.
pub(super) fn narrow(scope: &E2eScope, tests: Vec<String>) -> Result<Vec<String>> {
    if scope.tier == E2eTier::Full {
        return Ok(tests);
    }
    let wanted = |file: &str| {
        scope
            .specs
            .iter()
            .any(|spec| spec.strip_prefix("tests/") == Some(file))
    };
    if let Some(spec) = scope.specs.iter().find(|spec| {
        !tests
            .iter()
            .any(|test| file_of(test).is_some_and(|file| spec.strip_prefix("tests/") == Some(file)))
    }) {
        return Err(format!(
            "AOE_E2E_SCOPE names {spec}, in which Playwright found no test: the selection and the checkout disagree"
        ));
    }
    Ok(tests
        .into_iter()
        .filter(|test| file_of(test).is_some_and(wanted))
        .collect())
}

#[cfg(test)]
mod tests;
