//! Research branches keep their measurements local.
pub(crate) mod guard;
use std::path::Path;
pub(crate) const RULES: &str = "You are in charge of this experiment. Record the question, measurement and result in the issue. Keep saves, recordings and original assets outside Git. Ship an adopted change on a feature branch.";
/// Whether the checkout at `root` is on an experiment branch.
pub(crate) fn here(root: &Path) -> bool {
    crate::ship::git::git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .is_ok_and(|branch| branch.starts_with(guard::PREFIX))
}
