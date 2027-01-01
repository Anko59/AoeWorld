//! A card, hidden rank or unit unlock needs one attainable combination of
//! prerequisites. Bound the work for counted alternatives at load time.
use super::CivilisationRules;
use crate::Tech;
use crate::civilisation::ResearchPrerequisites;

// Per query, shared by its recursive branches. No state persists across orders.
struct Search(std::cell::Cell<Option<usize>>);
impl Default for Search {
    fn default() -> Self {
        Self(std::cell::Cell::new(Some(Self::STEPS)))
    }
}
impl Search {
    const STEPS: usize = 10_000;
    fn step(&self) -> bool {
        let remaining = self.0.get().and_then(|n| n.checked_sub(1));
        self.0.set(remaining);
        remaining.is_some()
    }
    fn check(&self) -> Result<(), String> {
        self.0.get().map(|_| ()).ok_or_else(|| {
            format!(
                "catalogue prerequisite search exceeds {} steps",
                Self::STEPS
            )
        })
    }
}

impl CivilisationRules {
    // At load time visit every alternative, even when the first one
    // succeeds. A later choice may rule out that first path.
    pub(crate) fn check_search_limit(&self) -> Result<(), String> {
        for (&tech, &(site, _, _)) in &self.roster.cards {
            if site
                .rules()
                .requires
                .and_then(|k| self.building_binding(k))
                .is_some_and(|b| b.required.is_some())
            {
                return Err(format!(
                    "civilisation {} row {tech:?}: gated construction prerequisite",
                    self.id()
                ));
            }
            if self.tech(tech).is_some_and(|row| row.is_automatic())
                && self
                    .building_binding(site)
                    .is_some_and(|b| b.required.is_some())
            {
                return Err(format!(
                    "civilisation {} row {tech:?}: automatic card at gated producer",
                    self.id()
                ));
            }
        }
        for need in self
            .roster
            .cards
            .keys()
            .filter(|&&tech| self.tech_available(tech))
            .map(|t| ResearchPrerequisites {
                technologies: t.bit(),
                required: 1,
            })
            .chain(self.replacements().map(|step| step.requirement))
            .chain(self.roster.units.values().filter_map(|unit| unit.counted))
        {
            let search = Search::default();
            let found = std::cell::Cell::new(false);
            self.reachable(&search, 0, self.unavailable_techs, need, &|_| {
                found.set(true);
                // Keep searching to enforce the budget across all alternatives.
                false
            });
            search.check().map_err(|why| {
                format!(
                    "civilisation {} prerequisite row {need:?}: {why}",
                    self.id()
                )
            })?;
            if !found.get() && need.technologies & !self.unavailable_techs != 0 {
                return Err(format!(
                    "civilisation {} prerequisite row {need:?}: unreachable dependency cycle",
                    self.id()
                ));
            }
        }
        Ok(())
    }

    fn reachable(
        &self,
        search: &Search,
        chosen: u128,
        mut blocked: u128,
        goal: ResearchPrerequisites,
        accept: &impl Fn(u128) -> bool,
    ) -> bool {
        if !search.step() {
            return false;
        }
        if chosen & blocked != 0 {
            return false;
        }
        // Consume prerequisites in purchase order. A cycle cannot justify
        // itself. Only branch when a counted group really offers a choice.
        let mut done = 0;
        let need = loop {
            let mut pending = chosen & !done;
            let prior = done;
            let mut missing = None;
            let mut alternatives = 0;
            while pending != 0 {
                let code = pending.trailing_zeros() as u8;
                pending &= pending - 1;
                let Some(tech) = Tech::from_code(code) else {
                    return false;
                };
                if !self.tech_available(tech) {
                    return false;
                }
                if let Some(card) = self.card(tech) {
                    let producer = self
                        .building_binding(card.building)
                        .and_then(|b| b.required)
                        .map_or(0, Tech::bit);
                    // The initial Town Center predates the age for building another.
                    let age = if card.building == crate::BuildingKind::TownCenter
                        || self.tech(tech).is_some_and(|r| r.is_automatic())
                    {
                        card.age
                    } else {
                        crate::civilisation::Catalogue(Some(self))
                            .building(card.building)
                            .map_or(card.age, |b| b.age.max(card.age))
                    };
                    let mandatory = [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
                        .into_iter()
                        .take(age as usize)
                        .filter(|advance| self.card(*advance).is_some())
                        .fold(producer, |mask, advance| mask | advance.bit());
                    if mandatory & !done != 0 {
                        if mandatory & !chosen != 0 {
                            missing = Some(ResearchPrerequisites {
                                technologies: mandatory,
                                required: mandatory.count_ones() as u8,
                            });
                        }
                        continue;
                    }
                }
                if let Some(req) = self.tech(tech).and_then(|row| row.requirement)
                    && !req.met(done)
                {
                    if !req.met(chosen) {
                        missing = Some(req);
                    } else {
                        alternatives |= req.technologies & !(chosen | blocked);
                    }
                } else {
                    done |= tech.bit();
                }
            }
            if chosen == done {
                if goal.met(done) {
                    return accept(done);
                }
                break goal;
            }
            if done == prior {
                if let Some(req) = missing {
                    break req;
                }
                // Chosen cards may wait on each other. Any unfinished
                // counted group can break that cycle with an extra card.
                if alternatives == 0 {
                    return false;
                }
                break ResearchPrerequisites {
                    technologies: alternatives,
                    required: 1,
                };
            }
        };
        let mut choices = need.technologies & !(blocked | chosen);
        while search.0.get().is_some() && need.met(chosen | choices) {
            if (need.technologies & (chosen | choices)).count_ones() == u32::from(need.required) {
                return self.reachable(search, chosen | choices, blocked, goal, accept);
            }
            let bit = choices & choices.wrapping_neg();
            if self.reachable(search, chosen | bit, blocked, goal, accept) {
                return true;
            }
            choices ^= bit;
            blocked |= bit;
        }
        false
    }
}

impl CivilisationRules {
    pub(super) fn necessarily_after(
        &self,
        later: ResearchPrerequisites,
        earlier: ResearchPrerequisites,
    ) -> bool {
        let search = Search::default();
        !self.reachable(&search, 0, self.unavailable_techs, later, &|done| {
            !earlier.met(done)
        }) && search.check().is_ok()
    }
}
