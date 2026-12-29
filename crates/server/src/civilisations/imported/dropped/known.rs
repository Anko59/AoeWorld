//! The kinds of native effects the game does not have yet, each with its
//! reason. Repairing one means deleting its entry: a test asks for it.
use super::{
    Kind, Side, Source,
    What::{self, BuildingAttribute, Operation, Resource, UnitAttribute},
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

// Each operand expands to its own entry so that the audit also detects
// the last use of one operand disappearing from a group.
macro_rules! reasons {
    ($($source:ident $side:ident $what:ident [$($id:literal),+] => $why:literal;)+) => {
        pub const KNOWN: &[Known] = &[
            $($(Known {
                sources: &[Source::$source],
                side: Side::$side,
                what: $what($id),
                reason: $why,
            },)+)+
        ];
    };
}

reasons! {
    Start Own UnitAttribute [9] => "a multiplier cannot add a missing attack class or change a zero attack";
    Start Own UnitAttribute [10] => "the targeted record supplies no separate weapon timer";
    Start Own UnitAttribute [13] => "only bound gathering jobs and production sites have a work rate";
    Start Own UnitAttribute [42,43,54,58,111,112,158] => "the unit recipe has no field for this task or ability parameter";
    Start Own UnitAttribute [102,107] => "no independent starting volley count or missile cap";
    Start Own UnitAttribute [119] => "projectiles stop at the first target";
    Start Own BuildingAttribute [0,104,106] => "not a separate health or price baseline for this building variant";
    Start Own BuildingAttribute [2] => "building garrison limits are fixed by the site";
    Start Own BuildingAttribute [21,23,26,27,30,63,66,107] => "no starting override for this building weapon or task parameter";
    Start Own Resource [4] => "population support comes from buildings";
    Start Own Resource [33] => "no interpreter for native effect functions";
    Start Own Resource [78] => "the market uses a shared fee";
    Start Own Resource [85] => "the command leaves the initial research cost factor unchanged";
    Start Own Resource [90] => "healers use a fixed reach";
    Start Own Resource [97] => "no special livestock ownership rule";
    Start Own Resource [204,209] => "no initial reveal of remote actors";
    Start Own Resource [211,272,273] => "no personal high or low ground modifier";
    Start Own Resource [215,241,254,267,276,297,298,299,502] => "no extra income from this source";
    Start Own Resource [234] => "no per-player spawn limit";
    Start Own Resource [237,238,239] => "no credit on placing a nearby farm";
    Start Own Resource [269] => "research completion does not run a reward effect";
    Start Own Resource [291] => "no positive razing credit on a bound target";
    Start Own Resource [292] => "decay does not depend on the gathering player";
    Start Own Resource [507,512,563] => "no starting rule reads this era-specific player resource";
    Start Own Operation [3] => "no starting replacement for this actor pair";
    Start Own Operation [7] => "a starting effect cannot place actors";
    Start Own Operation [8] => "only hidden grants resolved by the importer take effect at start";
    Start Own Operation [101,103] => "only a bound paid or timed research recipe can be adjusted";
    Start Allies BuildingAttribute [21] => "no allied projectile replacement";
    Start Allies Resource [33] => "no allied effect functions";
    Start Allies Operation [8] => "no shared technology grant at start";
    Start Enemies Resource [33] => "no hostile effect functions";
    Start Neutral Resource [33] => "no neutral effect functions";

    Age Own UnitAttribute [126,127] => "no age-dependent unit task parameters";
    Age Own BuildingAttribute [104] => "the targeted variant has no construction price of its own";
    Age Own BuildingAttribute [107] => "the missile cap cannot change independently of the volley";
    Age Own Resource [32,33] => "age advances do not dispatch native effect functions";
    Age Own Resource [218] => "no age-specific limit on settlement sites";
    Age Own Operation [2,3] => "age advances cannot toggle or replace this actor";
    Age Own Operation [101,103] => "no individual research price or time changes on age advance";

    Team Own UnitAttribute [5] => "allied movement speeds are not shared";
    Team Own UnitAttribute [13] => "only gathering and production have allied work rates";
    Team Own UnitAttribute [20,23,161] => "no shared minimum range, displayed range or ability parameter";
    Team Own UnitAttribute [100] => "no allied training discount";
    Team Own BuildingAttribute [0] => "no allied building health adjustment";
    Team Own BuildingAttribute [21,23] => "no allied projectile or displayed range override";
    Team Own BuildingAttribute [100,106] => "no allied construction discount";
    Team Own Resource [89] => "healing speed is not shared";
    Team Own Resource [178,179] => "conversion resistance is not shared";
    Team Own Resource [191,225,251,504] => "no allied adjustment to this income source";
    Team Own Resource [210] => "relic locations are not revealed by alliance";
    Team Own Resource [271] => "repair prices have no team modifier";
    Team Own Operation [103] => "only global research time and site rates are shared";
    Team Allies Operation [8] => "team research cannot unlock another player's technology";

    Technology Own UnitAttribute [1,5,8,9,10,11,12,22,23,44,115] => "no reachable research card or bound combat record for this change";
    Technology Own UnitAttribute [13,14] => "no researched work or carry modifier for this job";
    Technology Own UnitAttribute [16,20,42,57,65,66,73,74,77,130,158] => "the researched unit profile has no field for this weapon or task parameter";
    Technology Own UnitAttribute [59,60,61,62,81] => "no charge attack";
    Technology Own UnitAttribute [63] => "only armour bypass and its resistance have combat rules";
    Technology Own UnitAttribute [101,103,104,105] => "no reachable research and training recipe for this change";
    Technology Own UnitAttribute [107] => "the missile cap cannot change independently of the volley";
    Technology Own UnitAttribute [110] => "a unit takes a whole population place";
    Technology Own UnitAttribute [125] => "a unit has one kind of projectile";
    Technology Own BuildingAttribute [1,12] => "the foundation has no independent sight or range after completion";
    Technology Own BuildingAttribute [9] => "only primary piercing damage changes on buildings";
    Technology Own BuildingAttribute [22,24,63] => "no researched building blast, resistance or ability flags";
    Technology Own BuildingAttribute [23] => "displayed range has no independent building stat";
    Technology Own BuildingAttribute [104,106] => "no bound construction recipe for this research change";
    Technology Own BuildingAttribute [107] => "the missile cap cannot change independently of the volley";
    Technology Own Resource [33] => "no interpreter for native effect functions";
    Technology Own Resource [78] => "no researched market fee";
    Technology Own Resource [176,177,178,179,180,181,182] => "no researched conversion timing or chance adjustment";
    Technology Own Resource [191,208,236,245,266,287,502] => "no researched income modifier for this source";
    Technology Own Resource [203] => "research does not reveal the map";
    Technology Own Resource [234] => "no researched spawn limit";
    Technology Own Resource [277] => "no extra fire damage from research";
    Technology Own Resource [288,289] => "no pasture food or animal production";
    Technology Own Resource [504,510,511,521,522,523,524,525,526,527,528,551,560,561,562] => "no researched rule reads this era-specific player resource";
    Technology Own Operation [2] => "only bound actor unlocks have a production gate";
    Technology Own Operation [3] => "a built-in structure cannot replace another";
    Technology Own Operation [7] => "research does not create units";
    Technology Own Operation [8,101] => "research does not change other research";
    Technology Own Operation [102] => "research does not rule out other research";
    Technology Allies UnitAttribute [100] => "research cannot discount allied units";
    Technology Allies BuildingAttribute [13] => "research cannot speed up allied sites";
    Technology Allies Operation [2,8] => "research does not grant allied actors or technologies";
    Technology Enemies Resource [191,196,198,225] => "research cannot change enemy relic income or victory timers";
    Technology Neutral Resource [191,196,198,225] => "research cannot change neutral relic income or victory timers";

    // These are hidden research rows with no resolved event. Applying them
    // at match start would give away effects before their prerequisites.
    Waiting Own UnitAttribute [0,5,8,9,13,51,101,109] => "no trigger for this hidden unit modifier";
    Waiting Own BuildingAttribute [8,48,49,101] => "no trigger for this hidden building modifier";
    Waiting Own Resource [0,1,2,3,91,92] => "no trigger for this hidden stockpile adjustment";
    Waiting Own Resource [234,266,283,512] => "no trigger for this hidden player modifier";
    Waiting Own Operation [2,3,7,8] => "no trigger for this hidden unlock, replacement, spawn or grant";
}
