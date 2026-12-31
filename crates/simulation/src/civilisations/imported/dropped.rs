//! Names the native bonus and technology commands that no rule takes up.
//!
//! A command counts as taken up when the compiled rules change without it, so
//! this needs no second list of what the compiler supports. One that is taken
//! up for some of its targets only is not found here.
use super::{
    BTreeMap, BTreeSet, Civilisation, CivilisationRules, Slots, TreeKind, bindings, built_in_tech,
};
use crate::civilisations::{CivilisationPack, NativeEffectCommand, passive::matches_object};
use std::fmt;

mod known;
pub use known::KNOWN;

/// The DAT's villager records by profession; the tree shows one villager.
const VILLAGER_CLASS: i16 = 4;
const VILLAGER: u16 = 83;
const VILLAGERS: [u16; 21] = [
    56, 57, 118, 120, 122, 123, 124, 156, 212, 214, 216, 218, 220, 222, 259, 293, 354, 579, 581,
    590, 592,
];
const TREBUCHET: u16 = 331;
const UNPACKED_TREBUCHET: u16 = 42;

/// When a command would act.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Source {
    Start,
    Age,
    Team,
    Technology,
    /// A hidden bonus whose trigger the importer does not know.
    Waiting,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Side {
    Own,
    Allies,
    Enemies,
    Neutral,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum What {
    UnitAttribute(i16),
    BuildingAttribute(i16),
    Resource(i16),
    Operation(u8),
}

/// What is missing, without saying whose it is.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Kind {
    pub source: Source,
    pub side: Side,
    pub what: What,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}, {:?}: {:?}", self.source, self.side, self.what)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
    pub civilisation: String,
    /// The DAT technology that carries the command, for `Technology` and `Waiting`.
    pub technology: Option<u16>,
    pub command: NativeEffectCommand,
    /// `None`: the game has nothing this command could act on.
    pub kind: Option<Kind>,
}

/// A hidden bonus the importer could not place: civilisation, DAT technology
/// and its commands.
pub type WaitingBonus = (u16, u16, Vec<NativeEffectCommand>);

/// The kinds that are not on the reasoned list, with how often each occurs.
pub fn unlisted(dropped: &[Dropped]) -> BTreeMap<Kind, usize> {
    let mut kinds = BTreeMap::new();
    for kind in dropped.iter().filter_map(|row| row.kind) {
        if !KNOWN.iter().any(|entry| entry.covers(kind)) {
            *kinds.entry(kind).or_default() += 1;
        }
    }
    kinds
}

#[derive(Clone, Copy)]
enum Place {
    Start,
    Age(usize),
    Team,
    Technology(u16),
}

impl Place {
    fn source(self) -> Source {
        match self {
            Self::Start => Source::Start,
            Self::Age(_) => Source::Age,
            Self::Team => Source::Team,
            Self::Technology(_) => Source::Technology,
        }
    }

    fn technology(self) -> Option<u16> {
        match self {
            Self::Technology(id) => Some(id),
            _ => None,
        }
    }

    fn commands(self, civ: &Civilisation) -> &[NativeEffectCommand] {
        match self {
            Self::Start => &civ.passive,
            Self::Age(age) => &civ.age_passive[age],
            Self::Team => &civ.team,
            Self::Technology(id) => civ.research.get(&id).map_or(&[], |row| &row.commands),
        }
    }

    fn with(self, civ: &Civilisation, commands: Vec<NativeEffectCommand>) -> Civilisation {
        let mut civ = civ.clone();
        match self {
            Self::Start => civ.passive = commands,
            Self::Age(age) => civ.age_passive[age] = commands,
            Self::Team => civ.team = commands,
            Self::Technology(id) => {
                if let Some(row) = civ.research.get_mut(&id) {
                    row.commands = commands;
                }
            }
        }
        civ
    }
}

/// Playable objects a command can act on.
type Targets = Vec<(u16, TreeKind, i16)>;

struct Survey<'a> {
    /// As the pack has it: compiling applies the match-start bonuses.
    civ: &'a Civilisation,
    slots: &'a Slots,
    own: &'a Targets,
    era: &'a Targets,
    /// The technologies a player can have, after the match-start bonuses.
    technologies: BTreeSet<u16>,
}

impl CivilisationPack {
    /// Every command that no rule takes up. `waiting` are the hidden bonuses
    /// the importer left out of the pack.
    pub fn dropped_effects(&self, waiting: &[WaitingBonus]) -> Result<Vec<Dropped>, String> {
        let slots = Slots::by_era(&self.civilisations)?;
        let mut eras: BTreeMap<&str, Targets> = BTreeMap::new();
        let mut own = Vec::new();
        for civ in &self.civilisations {
            let targets = targets(civ, &slots[civ.era.as_str()]);
            eras.entry(&civ.era).or_default().extend(&targets);
            own.push(targets);
        }
        let mut dropped = Vec::new();
        for (civ, own) in self.civilisations.iter().zip(&own) {
            let survey = Survey {
                civ,
                slots: &slots[civ.era.as_str()],
                own,
                era: &eras[civ.era.as_str()],
                technologies: technologies(civ)?,
            };
            survey.run(&mut dropped)?;
            for (_, technology, commands) in waiting.iter().filter(|row| row.0 == civ.id) {
                for &command in commands {
                    survey.name(Source::Waiting, Some(*technology), command, &mut dropped);
                }
            }
        }
        Ok(dropped)
    }
}

impl Survey<'_> {
    fn run(&self, dropped: &mut Vec<Dropped>) -> Result<(), String> {
        let full = rules(self.civ, self.slots)?;
        let cards: BTreeSet<_> = full
            .imported_technologies()
            .map(|(_, row)| row.native_id)
            .collect();
        let triggers: BTreeSet<_> = self
            .civ
            .tree
            .iter()
            .filter(|node| node.available)
            .filter_map(|node| node.trigger_tech)
            .collect();
        // The built-in technologies have effects of their own in the game.
        let technologies = self
            .civ
            .research
            .iter()
            .map(|(&id, _)| id)
            .filter(|id| self.technologies.contains(id))
            .filter(|&id| built_in_tech(id).is_none())
            .map(Place::Technology);
        for place in [Place::Start, Place::Team]
            .into_iter()
            .chain((0..3).map(Place::Age))
            .chain(technologies)
        {
            let commands = place.commands(self.civ);
            // Without a card nobody can research it, whatever it would do.
            let unreachable = place
                .technology()
                .is_some_and(|id| !cards.contains(&id) && !triggers.contains(&id));
            for (index, &command) in commands.iter().enumerate() {
                // The DAT says it once for each record of what is one thing here.
                let said_for_the_main_record = main_record(command.1).is_some_and(|main| {
                    commands.contains(&(command.0, main, command.2, command.3, command.4))
                });
                if said_for_the_main_record {
                    continue;
                }
                if unreachable || !self.taken_up(place, commands, index, &full) {
                    self.name(place.source(), place.technology(), command, dropped);
                }
            }
        }
        Ok(())
    }

    fn taken_up(
        &self,
        place: Place,
        commands: &[NativeEffectCommand],
        index: usize,
        full: &CivilisationRules,
    ) -> bool {
        // Rules that no longer compile have changed as well.
        let compile = |commands: Vec<_>| rules(&place.with(self.civ, commands), self.slots).ok();
        let mut others = commands.to_vec();
        let command = others.remove(index);
        compile(others).as_ref() != Some(full)
            // Another command can say the same: look at this one by itself.
            || compile(vec![command]) != compile(Vec::new())
    }

    fn name(
        &self,
        source: Source,
        technology: Option<u16>,
        command: NativeEffectCommand,
        dropped: &mut Vec<Dropped>,
    ) {
        if changes_nothing(command) || self.settled_elsewhere(source, command) {
            return;
        }
        dropped.push(Dropped {
            civilisation: self.civ.name.clone(),
            technology,
            command,
            kind: self
                .what(source, command)
                .map(|(side, what)| Kind { source, side, what }),
        });
    }

    /// The tree of the game data already says what is offered. The importer
    /// looks at the match-start grants of hidden research: it follows them or
    /// passes what they would have given as `waiting`.
    fn settled_elsewhere(
        &self,
        source: Source,
        (op, object, mode, _, value): NativeEffectCommand,
    ) -> bool {
        match op {
            2 => {
                let playable = self
                    .own
                    .iter()
                    .any(|row| i32::from(row.0) == i32::from(object));
                playable == (mode == 1)
            }
            8 | 18 => mode == 12 && source == Source::Start,
            102 => !self.technologies.contains(&(value as u16)),
            _ => false,
        }
    }

    fn what(
        &self,
        source: Source,
        (op, object, class, attribute, _): NativeEffectCommand,
    ) -> Option<(Side, What)> {
        let (side, base) = side(op);
        let targets = if side == Side::Own && source != Source::Team {
            self.own
        } else {
            self.era
        };
        let what = match base {
            0 | 4 | 5 => {
                let &(_, kind, _) = targets
                    .iter()
                    .find(|&&(id, _, own)| matches_object(id, own, object, class))?;
                if kind == TreeKind::Building {
                    What::BuildingAttribute(attribute)
                } else {
                    What::UnitAttribute(attribute)
                }
            }
            1 | 6 => What::Resource(object),
            2 | 3
                if !targets
                    .iter()
                    .any(|row| i32::from(row.0) == i32::from(object)) =>
            {
                return None;
            }
            101 | 103 if !self.has_technology(object) => return None,
            // One the tree does not know at all is hidden, and its effects are lost.
            8 if !self.has_technology(object) && self.refused_by_the_tree(object) => return None,
            _ => What::Operation(base),
        };
        Some((side, what))
    }

    fn has_technology(&self, id: i16) -> bool {
        u16::try_from(id).is_ok_and(|id| self.technologies.contains(&id))
    }

    fn refused_by_the_tree(&self, id: i16) -> bool {
        self.civ.tree.iter().any(|node| {
            (node.kind == TreeKind::Tech && i32::from(node.id) == i32::from(id))
                || node
                    .trigger_tech
                    .is_some_and(|own| i32::from(own) == i32::from(id))
        })
    }
}

/// The DAT repeats operations 0 to 9 for allies, enemies and neutral players.
fn side(op: u8) -> (Side, u8) {
    match op {
        10..=19 => (Side::Allies, op - 10),
        20..=29 => (Side::Enemies, op - 20),
        30..=39 => (Side::Neutral, op - 30),
        _ => (Side::Own, op),
    }
}

fn changes_nothing((op, _, mode, attribute, value): NativeEffectCommand) -> bool {
    match side(op).1 {
        1 => mode == 1 && value == 0.0,
        // The low byte of a packed attack or armour value is its amount.
        4 if matches!(attribute, 8 | 9) => (value as i32).unsigned_abs() & 255 == 0,
        4 => value == 0.0,
        5 if matches!(attribute, 8 | 9) => (value as i32).unsigned_abs() & 255 == 100,
        5 | 6 => value == 1.0,
        _ => false,
    }
}

fn rules(civ: &Civilisation, slots: &Slots) -> Result<CivilisationRules, String> {
    let mut civ = civ.clone();
    civ.apply_passive_objects()?;
    civ.compiled(slots)
}

/// Research cards, and what brings an offered unit or building.
fn technologies(civ: &Civilisation) -> Result<BTreeSet<u16>, String> {
    let mut civ = civ.clone();
    civ.apply_passive_objects()?;
    Ok(civ
        .tree
        .iter()
        .filter(|node| node.available)
        .flat_map(|node| {
            let card = (node.kind == TreeKind::Tech).then_some(node.id);
            [card, node.trigger_tech]
        })
        .flatten()
        .collect())
}

impl Civilisation {
    /// The technologies whose effects `dropped_effects` looks at in the pack.
    pub fn surveyed_technologies(&self) -> Result<BTreeSet<u16>, String> {
        let mut ids = technologies(self)?;
        ids.retain(|&id| built_in_tech(id).is_none() && self.research.contains_key(&id));
        Ok(ids)
    }
}

/// The record that stands for the whole thing in the game.
fn main_record(object: i16) -> Option<i16> {
    let id = u16::try_from(object).ok()?;
    let main = if VILLAGERS.contains(&id) {
        VILLAGER
    } else if bindings::TOWN_CENTER_AGES.contains(&id) {
        bindings::TOWN_CENTER
    } else if bindings::DOCK_AGES.contains(&id) {
        bindings::DOCK
    } else {
        return None;
    };
    i16::try_from(main).ok()
}

fn targets(civ: &Civilisation, slots: &Slots) -> Targets {
    let class = |id| civ.objects.get(&id).map_or(-1, |row| row.unit_class);
    let mut targets: Targets = std::iter::once(VILLAGER)
        .chain(VILLAGERS)
        .map(|id| (id, TreeKind::Unit, VILLAGER_CLASS))
        .collect();
    for node in civ.tree.iter().filter(|node| node.available) {
        let playable = match node.kind {
            TreeKind::Unit => slots.unit(node.id).is_some(),
            TreeKind::Building => slots.building(node.id).is_some(),
            TreeKind::Tech => false,
        };
        if playable {
            targets.push((node.id, node.kind, class(node.id)));
            let ages = match (node.kind, node.id) {
                (TreeKind::Building, bindings::TOWN_CENTER) => &bindings::TOWN_CENTER_AGES[..],
                (TreeKind::Building, bindings::DOCK) => &bindings::DOCK_AGES[..],
                _ => &[],
            };
            targets.extend(ages.iter().map(|&id| (id, node.kind, class(node.id))));
        }
        if node.id == TREBUCHET && node.kind == TreeKind::Unit {
            targets.push((
                UNPACKED_TREBUCHET,
                TreeKind::Unit,
                class(UNPACKED_TREBUCHET),
            ));
        }
    }
    let foundation = bindings::TOWN_CENTER_CONSTRUCTION;
    targets.push((foundation, TreeKind::Building, class(foundation)));
    targets
}
