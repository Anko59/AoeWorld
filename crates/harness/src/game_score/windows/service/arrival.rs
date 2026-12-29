use super::*;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(in crate::game_score) struct Arrival {
    /// Movement orders of every kind seen starting in the window.
    pub orders_given: u64,
    /// Order to standing for army recruits observed arriving in the window.
    pub army_mean_ticks: Option<u64>,
    /// Orders that begin eight tiles or more from their goal, without a target
    /// to attack: the only ones that say how well units get where they are sent.
    pub marches: OrderCounts,
    /// Orders that begin closer.
    pub short_orders: OrderCounts,
    /// Orders towards a target to attack: they end where the weapon reaches.
    pub chases: OrderCounts,
    /// Marches arrived in parts per thousand of the marches that ended.
    pub marches_arrived_permille: Option<u64>,
    /// From a march showing to its arrival.
    pub march_ticks: Quantiles,
    /// From the order showing to the unit stepping (its position changing).
    pub order_to_first_step_ticks: Quantiles,
}

impl Arrival {
    pub(super) fn army_mean(counters: &BTreeMap<String, u64>) -> Option<u64> {
        counters
            .get("army_arrival_ticks")?
            .checked_div(*counters.get("army_arrivals")?)
    }

    /// Every order that got within two tiles of its goal, whatever its kind.
    pub fn arrived(&self) -> u64 {
        self.marches.arrived + self.short_orders.arrived + self.chases.arrived
    }
}
