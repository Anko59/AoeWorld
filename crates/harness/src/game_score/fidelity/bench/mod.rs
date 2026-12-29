//! The benchmark of unwatched fights: big mixed battles and attacks on towns of public AI games,
//! each played watched several times and unwatched, written out whole, and graded against any
//! prediction of how they end. See docs/scale/unseen-bench.md.
mod find;
mod grading;
mod outcome;
mod record;
mod score;
#[cfg(test)]
mod tests;

pub use grading::Options as GradeOptions;
pub use grading::run as grade;
pub(super) use record::record;
