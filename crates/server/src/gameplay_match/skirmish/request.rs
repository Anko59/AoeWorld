use crate::civilisations::Catalog;
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StartRequest {
    #[serde(default)]
    pub(super) map_hash: String,
    #[serde(default)]
    pub(super) opponents: usize,
    #[serde(default)]
    pub(super) relic_victory: bool,
    /// Resume this saved game instead of placing new villages.
    #[serde(default)]
    pub(super) save: Option<String>,
    /// Human first, then AI seats in setup order. A null slot takes a
    /// civilisation from near its start, shared out over the roster.
    #[serde(default)]
    pub(super) civilisations: Option<Vec<Option<u16>>>,
    /// The AI level of each opponent in setup order (`light`, `middle`, `heavy`,
    /// or `mix`). A null or omitted level plays the usual AI of the server.
    #[serde(default)]
    pub(super) levels: Option<Vec<Option<String>>>,
}

impl StartRequest {
    pub(super) fn validate_civilisations(
        &self,
        catalog: Option<&Catalog>,
        resuming: bool,
    ) -> Result<(), String> {
        if resuming && self.civilisations.is_some() {
            return Err("a saved match already has civilisations".into());
        }
        match catalog {
            Some(catalog) => catalog.validate(self.civilisations.as_deref(), self.opponents + 1),
            None if self.civilisations.is_some() => {
                Err("the server has no installed civilisation catalogue".into())
            }
            None => Ok(()),
        }
    }
}
