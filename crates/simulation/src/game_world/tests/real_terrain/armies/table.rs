use super::march::run_cell;
use super::scene::{Cell, Shape};
use super::*;
use std::io::Write as _;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.cache/armies");

fn cell(label: &str, shape: Shape, kind: UnitKind, count: usize, general: bool) {
    let row = run_cell(
        Cell {
            shape,
            kind,
            count,
            general,
        },
        900,
    );
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{ROOT}/{label}.tsv"))
        .unwrap();
    writeln!(file, "{}", row.tsv()).unwrap();
    let mut diag = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{ROOT}/{label}.diag"))
        .unwrap();
    writeln!(diag, "== {}\n{}", row.label, row.diagnosis).unwrap();
}

macro_rules! cells {
    ($($name:ident $shape:ident { $($kind:ident $count:literal $general:literal;)* })*) => {
        $(#[test]
        fn $name() {
            let Ok(label) = std::fs::read_to_string(format!("{ROOT}/enabled")) else {
                return;
            };
            $(cell(label.trim(), Shape::$shape, UnitKind::$kind, $count, $general);)*
        })*
    };
}

cells! {
    river River {
        Champion 100 false;
        Champion 100 true;
        Champion 400 false;
        Champion 400 true;
        Paladin 100 false;
        Paladin 100 true;
        Paladin 400 false;
        Paladin 400 true;
        SiegeRam 100 false;
        SiegeRam 100 true;
        SiegeRam 400 false;
        SiegeRam 400 true;
        General 100 false;
        General 100 true;
        General 400 false;
        General 400 true;
        Mangonel 20 false;
    }
    forest Forest {
        Champion 100 false;
        Champion 100 true;
        Champion 400 false;
        Champion 400 true;
        Paladin 100 false;
        Paladin 100 true;
        Paladin 400 false;
        Paladin 400 true;
        SiegeRam 100 false;
        SiegeRam 100 true;
        SiegeRam 400 false;
        SiegeRam 400 true;
        General 100 true;
        General 400 true;
        Mangonel 20 false;
    }
    pass Pass {
        Champion 100 false;
        Champion 100 true;
        Champion 400 false;
        Champion 400 true;
        Paladin 100 false;
        Paladin 100 true;
        Paladin 400 false;
        Paladin 400 true;
        SiegeRam 100 false;
        SiegeRam 100 true;
        SiegeRam 400 false;
        SiegeRam 400 true;
        General 100 true;
        General 400 true;
        Mangonel 20 false;
        Mangonel 20 true;
    }
    bank Bank {
        Paladin 100 false;
        Paladin 100 true;
        General 100 true;
        Champion 100 true;
    }
}
