//! A card, hidden rank or unit unlock needs one attainable combination of
//! prerequisites. Choices must stay compatible through their ancestors.
use super::CivilisationRules;
use crate::Tech;
use crate::civilisation::ResearchPrerequisites;

// Per query, shared by its recursive branches. No state persists across orders.
pub(crate) struct Search(std::cell::Cell<Option<usize>>);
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
        for &tech in self.roster.cards.keys() {
            let search = Search::default();
            self.effect_after(&search, tech, self.mandatory_research(tech));
            search.check()?;
        }
        for need in self
            .roster
            .cards
            .keys()
            .map(|t| ResearchPrerequisites {
                technologies: t.bit(),
                required: 1,
            })
            .chain(self.replacements().map(|step| step.requirement))
            .chain(self.roster.units.values().filter_map(|unit| unit.counted))
        {
            let search = Search::default();
            self.reachable(&search, 0, self.unavailable_techs, need, &|_| false);
            search.check()?;
        }
        Ok(())
    }

    pub(crate) fn conflicting_prerequisites(&self, tech: Tech) -> bool {
        let need = ResearchPrerequisites {
            technologies: tech.bit(),
            required: 1,
        };
        !self.reachable(
            &Search::default(),
            tech.bit(),
            self.unavailable_techs,
            need,
            &|_| true,
        )
    }

    pub(in crate::game_world::civilisation) fn contributes(
        &self,
        tech: Tech,
        need: ResearchPrerequisites,
        before: u128,
        search: &Search,
        changes: impl Fn(u128) -> bool,
    ) -> bool {
        let bit = tech.bit();
        need.technologies & bit != 0
            && !need.met(before)
            && self.reachable(
                search,
                (before & !self.unavailable_techs) | bit,
                self.unavailable_techs,
                need,
                &|done| !need.met(done & !bit) && changes(done),
            )
    }

    pub(in crate::game_world::civilisation) fn unlocks_unit(
        &self,
        search: &Search,
        unit: &crate::civilisation::UnitEntry<'_>,
        tech: Tech,
        before: u128,
    ) -> bool {
        unit.sites.iter().any(|site| {
            let direct = unit.required == Some(tech) || site.required == Some(tech);
            if !direct
                && unit
                    .counted
                    .is_none_or(|need| need.technologies & tech.bit() == 0)
            {
                return false;
            }
            let Some(producer) = crate::civilisation::Catalogue(Some(self)).building(site.building)
            else {
                return false;
            };
            if !self.building_available(site.building) {
                return false;
            }
            let ages = [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
                .into_iter()
                .take(unit.age.max(producer.age) as usize)
                .filter(|&t| self.card(t).is_some());
            let chosen = ages
                .chain(
                    [unit.required, site.required, producer.required]
                        .into_iter()
                        .flatten(),
                )
                .fold((before & !self.unavailable_techs) | tech.bit(), |m, t| {
                    m | t.bit()
                });
            let goal = unit.counted.unwrap_or(ResearchPrerequisites {
                technologies: tech.bit(),
                required: 1,
            });
            self.reachable(search, chosen, self.unavailable_techs, goal, &|done| {
                direct || !goal.met(done & !tech.bit())
            })
        })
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
        for (tech, rivals) in &self.roster.exclusions {
            if chosen & tech.bit() != 0 {
                blocked |= rivals;
            }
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
                    let ages = [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
                        .into_iter()
                        .take(card.age as usize)
                        .filter(|advance| self.card(*advance).is_some())
                        .fold(0, |mask, advance| mask | advance.bit());
                    if ages & !done != 0 {
                        if ages & !chosen != 0 {
                            missing = Some(ResearchPrerequisites {
                                technologies: ages,
                                required: ages.count_ones() as u8,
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
