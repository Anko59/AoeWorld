//! Asks today's General and changes nothing.
use crate::general::*;

#[derive(Debug, Default)]
pub struct Mind;

impl GeneralMind for Mind {
    fn command(&self, view: &GeneralView) -> GeneralPlan {
        TodaysGeneral.command(view)
    }
}
