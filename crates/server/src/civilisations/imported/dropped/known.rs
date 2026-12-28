//! The kinds of native effects the game does not have yet, each with its
//! reason. Repairing one means deleting its entry: a test asks for it.
use super::{
    Kind, Side, Source,
    What::{self, BuildingAttribute, Operation, UnitAttribute},
};

pub struct Known {
    pub sources: &'static [Source],
    pub side: Side,
    pub what: What,
    pub reason: &'static str,
}

impl Known {
    pub fn covers(&self, kind: Kind) -> bool {
        self.sources.contains(&kind.source) && self.side == kind.side && self.what == kind.what
    }
}

const fn researched(what: What, reason: &'static str) -> Known {
    Known {
        sources: &[Source::Technology],
        side: Side::Own,
        what,
        reason,
    }
}

const CHARGE: &str = "no charge attack";
const PASS_THROUGH: &str = "projectiles stop at the first target";
const POISON: &str = "no poison";

pub const KNOWN: &[Known] = &[
    researched(BuildingAttribute(9), "structures keep their attack"),
    researched(BuildingAttribute(10), "structures keep their reload time"),
    researched(BuildingAttribute(12), "structures keep their range"),
    researched(BuildingAttribute(130), "garrisoned infantry does not fire"),
    researched(UnitAttribute(19), "projectiles do not lead a moving target"),
    researched(UnitAttribute(59), CHARGE),
    researched(UnitAttribute(60), CHARGE),
    researched(UnitAttribute(61), CHARGE),
    researched(UnitAttribute(62), CHARGE),
    researched(
        UnitAttribute(63),
        "of the ability flags only armour bypass and its resistance exist",
    ),
    researched(UnitAttribute(67), PASS_THROUGH),
    researched(UnitAttribute(68), PASS_THROUGH),
    researched(UnitAttribute(69), PASS_THROUGH),
    researched(UnitAttribute(81), CHARGE),
    researched(UnitAttribute(110), "a unit takes a whole population place"),
    researched(UnitAttribute(119), PASS_THROUGH),
    researched(UnitAttribute(125), "a unit has one kind of projectile"),
    researched(UnitAttribute(145), POISON),
    researched(UnitAttribute(146), POISON),
    researched(UnitAttribute(147), POISON),
    researched(Operation(3), "a built-in structure cannot replace another"),
    researched(Operation(7), "research does not create units"),
    researched(Operation(8), "research does not change other research"),
    researched(Operation(102), "research does not rule out other research"),
];
