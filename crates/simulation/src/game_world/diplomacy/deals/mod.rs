//! A pair has one open offer, a cooling-off interval, or no entry at all.
use super::*;
use aoe_core::{DEAL_SECONDS, DealAction, DealClauses, DealOutcome, DealSeat, DealTerms, OpenDeal};
use serde::{Deserialize, Serialize};

mod index;
mod land;
mod settle;
pub(super) use index::Deadlines;
use land::Estate;

type Pair = (PlayerId, PlayerId);
const REFUSAL_SECONDS: u32 = 120;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Deals {
    next_id: u32,
    accepted: u32,
    pairs: BTreeMap<Pair, Negotiation>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Negotiation {
    until: u64,
    // None is the pause after a refusal.
    pending: Option<Proposal>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Proposal {
    id: u32,
    from: PlayerId,
    to: PlayerId,
    terms: DealTerms,
    // Pin membership at offer time. A changed province requires fresh consent.
    land: [Estate; 2],
}

impl Deals {
    pub(super) fn valid(&self, players: &BTreeSet<PlayerId>, now: u64) -> bool {
        let mut ids = BTreeSet::new();
        self.accepted <= self.next_id
            && self.pairs.iter().all(|(&(a, b), state)| {
                let duration = if state.pending.is_some() {
                    DEAL_SECONDS
                } else {
                    REFUSAL_SECONDS
                };
                let limit = u64::from(duration) * u64::from(aoe_core::REFERENCE_HZ);
                a < b
                    && state.until >= now
                    && state.until - now <= limit
                    && players.contains(&a)
                    && players.contains(&b)
                    && state.pending.as_ref().is_none_or(|p| {
                        p.id > 0
                            && p.id <= self.next_id
                            && ids.insert(p.id)
                            && seat_pair(p.from, p.to) == (a, b)
                            && p.terms.valid()
                            && p.land[0].valid(&p.terms.give)
                            && p.land[1].valid(&p.terms.want)
                    })
            })
            && ids.len() <= (self.next_id - self.accepted) as usize
    }

    pub(super) fn retime(&mut self, at: impl Fn(u64) -> u64) {
        for entry in self.pairs.values_mut() {
            entry.until = at(entry.until);
        }
    }

    pub(super) fn hash(&self, hash: &mut blake3::Hasher) {
        if self.next_id > 0
            && let Ok(bytes) = postcard::to_allocvec(self)
        {
            hash.update(b"deals\0");
            hash.update(&bytes);
        }
    }
}

impl Diplomacy {
    pub(crate) fn rebuild_deadlines(&mut self) {
        self.deal_dates = Deadlines::default();
        self.truce_dates = Deadlines::default();
        for (&pair, state) in &self.peace.deals.pairs {
            self.deal_dates.start(pair, state.until);
        }
        for (&pair, &end) in &self.peace.truces {
            self.truce_dates.start(pair, end);
        }
    }

    fn remove_negotiation(&mut self, pair: Pair) -> Option<Proposal> {
        let old = self.peace.deals.pairs.remove(&pair)?;
        self.deal_dates.cancel(pair, old.until);
        old.pending
    }
}

impl GameWorld {
    pub fn deals_accepted(&self) -> u64 {
        u64::from(self.diplomacy.peace.deals.accepted)
    }

    pub fn open_deals(&self, viewer: PlayerId) -> impl Iterator<Item = OpenDeal> + '_ {
        self.diplomacy
            .deal_dates
            .others(viewer)
            .filter_map(move |other| {
                let state = self
                    .diplomacy
                    .peace
                    .deals
                    .pairs
                    .get(&seat_pair(viewer, other))?;
                let p = state.pending.as_ref()?;
                let ticks = state.until.saturating_sub(self.tick.0);
                let seconds = ticks.div_ceil(u64::from(self.config.tick_hz.max(1)));
                (seconds > 0).then(|| OpenDeal {
                    id: p.id,
                    from: p.from,
                    to: p.to,
                    terms: p.terms.clone(),
                    seconds_left: seconds.min(u64::from(DEAL_SECONDS)) as u32,
                    domain_counts: p.land.each_ref().map(|side| side.seats.len() as u32),
                })
            })
    }

    pub fn truce_partners(&self, viewer: PlayerId) -> impl Iterator<Item = PlayerId> + '_ {
        self.diplomacy.truce_dates.others(viewer)
    }

    pub fn deal_order(
        &mut self,
        player: PlayerId,
        other: PlayerId,
        action: DealAction,
    ) -> Result<(), EconomyError> {
        if action == DealAction::Seats {
            return self.list_seats(player, other);
        }
        self.validate_diplomacy_pair(player, other)?;
        if !action.valid() {
            return Err(EconomyError::InvalidTarget);
        }
        let pair = seat_pair(player, other);
        let state = self.diplomacy.peace.deals.pairs.get(&pair);
        if state.is_some_and(|s| s.until <= self.tick.0) {
            return Err(EconomyError::InvalidTarget);
        }
        let pending = state.and_then(|s| s.pending.as_ref());
        if let DealAction::Offer(terms) = action {
            if state.is_some() && pending.is_none_or(|p| p.from == player) {
                return Err(EconomyError::InvalidTarget);
            }
            let proposal = self.propose_deal(player, other, terms, pending)?;
            let id = proposal.id;
            let outcome = if pending.is_some() {
                DealOutcome::Countered
            } else {
                DealOutcome::Offered
            };
            self.diplomacy.peace.deals.next_id = id;
            self.diplomacy.remove_negotiation(pair);
            self.schedule(pair, DEAL_SECONDS, Some(proposal));
            self.deal_notice(player, other, id, outcome);
            return Ok(());
        }
        let p = pending.ok_or(EconomyError::InvalidTarget)?;
        let result = match action {
            DealAction::Accept { offer } if p.id == offer && p.to == player => {
                DealOutcome::Accepted
            }
            DealAction::Refuse { offer } if p.id == offer && p.to == player => DealOutcome::Refused,
            DealAction::Withdraw { offer } if p.id == offer && p.from == player => {
                DealOutcome::Withdrawn
            }
            _ => return Err(EconomyError::InvalidTarget),
        };
        let p = self
            .diplomacy
            .remove_negotiation(pair)
            .ok_or(EconomyError::InvalidTarget)?;
        if result == DealOutcome::Accepted {
            if let Err(error) = self.settle(&p) {
                self.deal_notice(player, other, p.id, DealOutcome::Invalidated);
                return Err(error);
            }
            self.diplomacy.peace.deals.accepted += 1;
        } else if result == DealOutcome::Refused {
            self.schedule(pair, REFUSAL_SECONDS, None);
        }
        self.deal_notice(player, other, p.id, result);
        Ok(())
    }

    fn schedule(&mut self, pair: Pair, seconds: u32, pending: Option<Proposal>) {
        let until = self
            .tick
            .0
            .saturating_add(u64::from(seconds) * u64::from(self.config.tick_hz));
        self.diplomacy
            .peace
            .deals
            .pairs
            .insert(pair, Negotiation { until, pending });
        self.diplomacy.deal_dates.start(pair, until);
    }

    fn deal_notice(&mut self, from: PlayerId, to: PlayerId, offer: u32, outcome: DealOutcome) {
        self.log_diplomacy(
            from,
            to,
            DiplomacyMessage::Notice(DiplomacyNotice::Deal { offer, outcome }),
        );
    }

    pub(crate) fn advance_deals(&mut self) {
        while let Some(pair) = self.diplomacy.deal_dates.pop_due(self.tick.0) {
            if let Some(state) = self.diplomacy.peace.deals.pairs.remove(&pair)
                && let Some(p) = state.pending
            {
                self.deal_notice(p.from, p.to, p.id, DealOutcome::Expired);
            }
        }
    }

    pub(super) fn invalidate_deals(&mut self, fallen: PlayerId) {
        let others: Vec<_> = self.diplomacy.deal_dates.others(fallen).collect();
        for other in others {
            if let Some(p) = self.diplomacy.remove_negotiation(seat_pair(fallen, other)) {
                self.deal_notice(p.from, p.to, p.id, DealOutcome::Invalidated);
            }
        }
    }
}
