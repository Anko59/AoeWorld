use super::super::handover::Handover;
use super::{land::Access, *};

fn settle_stock(
    mut bank: Stockpile,
    debit: [u32; 4],
    credit: [u32; 4],
) -> Result<Stockpile, EconomyError> {
    for (i, balance) in [
        &mut bank.food,
        &mut bank.wood,
        &mut bank.gold,
        &mut bank.stone,
    ]
    .into_iter()
    .enumerate()
    {
        *balance = balance
            .checked_sub(debit[i])
            .ok_or(EconomyError::InsufficientResources)?
            .checked_add(credit[i])
            .ok_or(EconomyError::InvalidTributeAmount)?;
    }
    Ok(bank)
}

impl GameWorld {
    fn check_stance(
        &self,
        a: PlayerId,
        b: PlayerId,
        terms: &DealTerms,
    ) -> Result<(), EconomyError> {
        if terms.stance == Some(DiplomaticStance::Ally) && self.at_war(a, b) {
            return Err(EconomyError::DiplomacyAtWar);
        }
        if terms.stance == Some(DiplomaticStance::Enemy) && self.truce_until(a, b).is_some() {
            return Err(EconomyError::DiplomacyTruce);
        }
        Ok(())
    }

    pub(super) fn propose_deal(
        &self,
        from: PlayerId,
        to: PlayerId,
        terms: DealTerms,
        previous: Option<&Proposal>,
    ) -> Result<Proposal, EconomyError> {
        self.check_stance(from, to, &terms)?;
        let id = self
            .diplomacy
            .peace
            .deals
            .next_id
            .checked_add(1)
            .ok_or(EconomyError::InvalidTarget)?;
        // The sender must be able to pay. The recipient's balance is private
        // and can change before their answer.
        settle_stock(
            self.player_economy(from)
                .ok_or(EconomyError::InvalidDiplomaticSeat)?
                .stockpile,
            terms.give.resources,
            terms.want.resources,
        )?;
        let give = self.estate(from, to, &terms.give, Access::Owner)?;
        let want = self.estate(to, from, &terms.want, Access::Request(previous))?;
        self.keep_seats(from, &give, &want)?;
        self.keep_seats(to, &want, &give)?;
        Ok(Proposal {
            id,
            from,
            to,
            terms,
            land: [give, want],
        })
    }

    fn keep_seats(
        &self,
        owner: PlayerId,
        give: &Estate,
        receive: &Estate,
    ) -> Result<(), EconomyError> {
        if receive.seats.is_empty() && self.deletes_last_seat(owner, &give.seats) {
            return Err(EconomyError::InvalidTarget);
        }
        Ok(())
    }

    fn plan_side(
        &self,
        from: PlayerId,
        to: PlayerId,
        terms: &DealClauses,
        promised: &Estate,
        receipt: &Estate,
    ) -> Result<Option<Handover>, EconomyError> {
        let land = self.estate(from, to, terms, Access::Owner)?;
        if &land != promised {
            return Err(EconomyError::InvalidTarget);
        }
        self.keep_seats(from, &land, receipt)?;
        if land.seats.is_empty() {
            return Ok(None);
        }
        self.plan_handover(from, to, &land.seats)
            .map(Some)
            .map_err(|_| EconomyError::InvalidTarget)
    }

    pub(super) fn settle(&mut self, p: &Proposal) -> Result<(), EconomyError> {
        let (a, b) = (p.from, p.to);
        let DealTerms {
            give,
            want,
            truce_seconds,
            stance,
        } = &p.terms;
        self.check_stance(a, b, &p.terms)?;
        let prepare = |player, debit, credit| {
            let mut economy = self
                .player_economy(player)
                .ok_or(EconomyError::InvalidDiplomaticSeat)?;
            *economy.debit_stock() = settle_stock(economy.stockpile, debit, credit)?;
            economy.clear_funded_shortage();
            Ok::<_, EconomyError>(economy)
        };
        let first = prepare(a, give.resources, want.resources)?;
        let second = prepare(b, want.resources, give.resources)?;
        // Compute both boundaries against exactly the same pre-exchange map.
        // No ownership, money, stance or timer changes until both walks succeed.
        let left = self.plan_side(a, b, give, &p.land[0], &p.land[1])?;
        let right = self.plan_side(b, a, want, &p.land[1], &p.land[0])?;

        let mut events = Vec::new();
        for (owner, recipient, land) in [(a, b, &p.land[0]), (b, a, &p.land[1])] {
            for &id in &land.seats {
                let seat = self.building(id).ok_or(EconomyError::InvalidTarget)?;
                let TileCoord { x, y } = seat.footprint.min;
                events.push((owner, recipient, DiplomacyEventKind::Land { x, y }));
            }
        }

        self.economy.players.insert(a, first);
        self.economy.players.insert(b, second);
        self.record_diplomacy_event(a, b, DiplomacyEventKind::Deal { offer: p.id });
        // One event per seat, including every seat of a province on either side.
        self.diplomacy.domains_traded += events.len() as u64;
        for (owner, recipient, event) in events {
            self.record_diplomacy_event(owner, recipient, event);
        }
        // The shot and its target still belong to the realms that signed.
        if *truce_seconds != 0 {
            self.start_truce(
                a,
                b,
                u64::from(*truce_seconds) * u64::from(self.config.tick_hz),
            );
        }
        let mut changed = Vec::new();
        for plan in [left, right].into_iter().flatten() {
            self.commit_handover(plan, &mut changed);
        }
        if let Some(stance) = *stance {
            for (from, to) in [(a, b), (b, a)] {
                self.apply_stance(from, to, stance);
            }
        }
        Ok(())
    }
}
