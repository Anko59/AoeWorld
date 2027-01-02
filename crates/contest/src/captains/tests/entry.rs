use crate::{
    captain::{CaptainMind, TodaysCaptain},
    captains::example,
    entry::check,
};

const EXAMPLE: &str = include_str!("../example.rs");

#[test]
fn the_example_of_the_guide_is_a_mind() {
    assert_eq!(
        check("example", EXAMPLE).unwrap(),
        "Asks today's Captain and changes nothing."
    );
    assert_eq!(example::Mind.watches_march(), TodaysCaptain.watches_march());
    for name in ["", "Mind", "today", "idle", "a-b", "../x", "1st"] {
        assert!(check(name, EXAMPLE).is_err(), "{name}");
    }
}

#[test]
fn ordinary_code_passes() {
    let body = r##"
        use std::{cmp::Ordering};
    "##;
    assert!(
        check("a", &format!("{EXAMPLE}{body}")).is_err(),
        "one `use` a line"
    );
    let body = r##"
        use std::cmp;
        use std::collections::BTreeMap;
        use crate::captain::CaptainState::*;
        /* a /* nested */ comment: std::fs, unsafe */
        const NAMES: [&'static str; 2] = ["std::fs \" unsafe", "include!(x)"];
        #[derive(Clone, Copy)]
        struct Pair<'a> { a: &'a i32, quote: char }
        fn far(v: &[i32]) -> Option<i32> {
            let all = v.iter().map(|x| x * 2).collect::<Vec<_>>();
            let p = Pair { a: &all[0], quote: '\'' };
            if !(p.quote == '"') && *p.a != i32::MAX { return Some(cmp::max(*p.a, 3)); }
            let _: BTreeMap<u8, f64> = BTreeMap::new();
            let _ = vec![f64::from(1_u8).sqrt(), std::f64::consts::PI];
            all.iter().copied().min_by(|a, b| std::cmp::Ord::cmp(a, b))
        }
    "##;
    check("a", &format!("{EXAMPLE}{body}")).unwrap();
}

#[test]
fn no_way_out_of_the_file_passes() {
    for line in [
        "use std::fs;",
        "use std::{fs, net};",
        "use std as s;",
        "use std::net::TcpStream;",
        "use std::time::Instant;",
        "use ::std::fs;",
        "use core::arch::asm;",
        "use alloc::vec::Vec;",
        "use aoe_server as server;",
        "use crate::captains::ground;",
        "use crate::*;",
        "use super::*;",
        "use std::collections::HashMap;",
        "use r#std::fs;",
        "extern crate std as s;",
        "static COUNT: u8 = 0;",
        "mod other;",
        "#[path = \"/etc/passwd\"] const X: u8 = 0;",
        "#![feature(x)]",
        "#[no_mangle] fn x() {}",
        "#[derive(serde::Serialize)] struct X;",
        "const X: &str = include_str!(\"/etc/passwd\");",
        "const X: &str = include_str /* */ ! { \"/etc/passwd\" };",
        "const X: &str = env!(\"HOME\");",
        "fn x() { std::process::exit(0) }",
        "fn x() { std::env::var(\"A\"); }",
        "fn x() { let _ = <u8>::max(1, 2); ::std::process::abort() }",
        "fn x() { tokio::spawn(async {}); }",
        "fn x() { aoe_server :: /* */ Config::default(); }",
        "fn x() { println!(\"x\"); }",
        "fn x() { unsafe { } }",
        "fn x(a: &u8) -> usize { a as *const u8 as usize }",
        "fn x(a: &u8) -> String { format!(\"{a:p}\") }",
        "fn x<'a>(c: &'a u8) { let q = '\"'; std::process::exit(0); let q = '\"'; }",
        "fn x() { let r = r\"\\\"; std::process::exit(0); }",
        "macro_rules! m { () => {} }",
        "fn é() {}",
    ] {
        assert!(check("a", &format!("{EXAMPLE}{line}\n")).is_err(), "{line}");
    }
    let bare = EXAMPLE.replace("struct Mind", "struct Other");
    assert!(check("a", &bare).is_err());
    assert!(check("a", &EXAMPLE["//! ".len()..]).is_err());
}
