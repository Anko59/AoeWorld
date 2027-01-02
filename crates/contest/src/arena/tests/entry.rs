use crate::{
    captain::{CaptainMind, TodaysCaptain},
    entry::check,
};

#[path = "../../captains/example.rs"]
pub(super) mod example;
#[path = "../../generals/example.rs"]
pub(super) mod general;

const EXAMPLE: &str = include_str!("../../captains/example.rs");

#[test]
fn the_example_of_the_guide_is_a_mind() {
    assert_eq!(
        check("example", EXAMPLE, "captain").unwrap(),
        "Asks today's Captain, and lets the archers stand staggered and hold their ground."
    );
    assert_eq!(example::Mind.watches_march(), TodaysCaptain.watches_march());
    for name in ["", "Mind", "today", "idle", "a-b", "../x", "1st"] {
        assert!(check(name, EXAMPLE, "captain").is_err(), "{name}");
    }
}

#[test]
fn ordinary_code_passes() {
    let body = r##"
        use std::{cmp, fmt::{self, Write as _}};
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
        impl fmt::Display for Pair<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}{:>4}: p{}", self.a, self.quote, r#"raw"#)
            }
        }
        #[allow(clippy::eq_op, unused_variables)]
        fn more(a: i32, b: Option<i32>) -> bool {
            let many = vec![0_u8; 3];
            let text = format!("{a} {b:?} {n}", n = many.len());
            <i32 as Ord>::max(a, 2) > <i32>::MAX - 1 && matches!(b, Some(1 | 2) if a > 3) || text.is_empty()
        }
    "##;
    check("a", &format!("{EXAMPLE}{body}"), "captain").unwrap();
}

#[test]
fn no_way_out_of_the_file_passes() {
    let refused = |line: &str| check("a", &format!("{EXAMPLE}{line}\n"), "captain").is_err();
    for line in ITEMS {
        assert!(syn::parse_str::<syn::File>(line).is_ok(), "no Rust: {line}");
        assert!(refused(line), "{line}");
    }
    for code in CODE {
        let line = format!("fn x(a: u8, v: &[u8]) {{ {code} }}");
        assert!(
            syn::parse_str::<syn::File>(&line).is_ok(),
            "no Rust: {line}"
        );
        assert!(refused(&line), "{line}");
    }
    for line in [
        "fn x() {",
        "fn x() { let r = r\"\\\"; }; \"",
        "#[path = ] fn x() {}",
    ] {
        assert!(refused(line), "{line}");
    }
    let bare = EXAMPLE.replace("struct Mind", "struct Other");
    assert!(check("a", &bare, "captain").is_err());
    assert!(check("a", &EXAMPLE["//! ".len()..], "captain").is_err());
}

#[test]
fn no_name_or_sentence_stops_the_site() {
    for name in ["footprint", "package_hash"] {
        assert!(check(name, EXAMPLE, "captain").is_err(), "{name}");
    }
    for idea in [
        "pages/ab",
        "footprint",
        "A \"foot print\"",
        "See \"pages/x",
        "\"units\" : [ {",
        "\"buildings\": [",
    ] {
        let source = EXAMPLE.replacen(
            "Asks today's Captain, and lets the archers stand staggered and hold their ground.",
            idea,
            1,
        );
        assert!(check("a", &source, "captain").is_err(), "{idea}");
    }
    let source = EXAMPLE.replacen("hold their ground.", "no footprint, units or pages.", 1);
    assert_ne!(source, EXAMPLE);
    check("a", &source, "captain").unwrap();
}

const ITEMS: &[&str] = &[
    "use std::fs;",
    "use std::{cmp, net};",
    "use std::{cmp::Ordering, {{fs::File}}};",
    "use std::{self as cmp};",
    "use std as cmp;",
    "use std::*;",
    "use {std as S};",
    "use std::net::TcpStream;",
    "use std::time::Instant as Ordering;",
    "use ::std::fs;",
    "use ::{std::fs};",
    "use core::arch::x86_64;",
    "use alloc::vec::Vec;",
    "use aoe_server as server;",
    "use crate::{captain as c, captains};",
    "use crate::*;",
    "use self::std::fs;",
    "use super::*;",
    "use std::collections::HashMap;",
    "use std::collections::hash_map as m;",
    "use std /* a */ :: // b\n fs;",
    "use r#std::fs;",
    "use std::r#fs;",
    "extern crate std as s;",
    "extern \"C\" { fn getpid() -> i32; }",
    "extern \"C\" fn x() {}",
    "static COUNT: u8 = 0;",
    "mod other;",
    "#[path = \"/etc/passwd\"] const X: u8 = 0;",
    "#[cfg_attr(all(), path = \"/etc/passwd\")] const X: u8 = 0;",
    "#[doc = include_str!(\"/etc/passwd\")] const X: u8 = 0;",
    "#[no_mangle] fn x() {}",
    "#[unsafe(no_mangle)] fn x() {}",
    "#[serde::x] struct X;",
    "#[derive(serde::Serialize)] struct X;",
    "#[derive(Serialize)] struct X;",
    "#[derive(Clone, ::std::fmt::Debug)] struct X;",
    "#[allow(long_running_const_eval)] const X: u8 = loop {};",
    "#[global_allocator] const X: u8 = 0;",
    "const X: &str = include_str!(\"/etc/passwd\");",
    "const X: &[u8] = std::include_bytes!(\"/etc/passwd\");",
    "const X: &str = include_str /* */ ! { \"/etc/passwd\" };",
    "include!(\"/etc/passwd\");",
    "const X: &str = env!(\"HOME\");",
    "const X: Option<&str> = option_env!(\"HOME\");",
    "const X: &str = concat!(env!(\"HOME\"));",
    "macro_rules! m { () => {} }",
    "fn é() {}",
    "fn x<T: ::std::io::Read>() {}",
    "fn x() -> impl std::io::Read {}",
    "fn x(a: &dyn std::any::Any) where u8: aoe_server::X {}",
    "fn x(a: *const u8) {}",
    "impl std::io::Write for Mind {}",
    "type X = [u8; ::std::process::id()];",
    "pub(in crate::captains) fn x() {}",
    "union X { a: u8 }",
    "async fn x() {}",
    "unsafe impl Send for Mind {}",
];

const CODE: &[&str] = &[
    "a > ::std::fs::read(\"x\").unwrap()[0];",
    "a >> ::std::process::id();",
    "a >= ::std::process::id();",
    "a < 1 || a > ::aoe_server::x();",
    "a as u32 > ::std::process::id();",
    "let f = |b: u8| -> u32 { ::std::process::id() };",
    "match a { _ => ::std::process::abort() }",
    "std::process::exit(0)",
    "process::abort()",
    "std::env::var(\"A\");",
    "<u8>::max(1, 2); ::std::process::abort()",
    "<std::fs::File>::open(\"x\");",
    "<std::fs::File as Clone>::clone(a);",
    "<u8 as std::io::Read>::read(a);",
    "<u8 as ::std::io::Read>::read(a);",
    "let <std::fs::File>::X { a } = a;",
    "let std::fs::File { .. } = a;",
    "let x = std::fs::Permissions { a };",
    "let x: Vec<Option<std::fs::File>> = vec![];",
    "v.iter().map(std::fs::read).collect::<Vec<_>>();",
    "v.iter().collect::<std::io::Result<u8>>();",
    "tokio::spawn::<u8>(a);",
    "aoe_server :: /* */ Config::default();",
    "println!(\"x\");",
    "std::println!(\"x\");",
    "dbg!(a);",
    "panic!();",
    "vec![1, std::process::id()];",
    "vec![std::process::id(); 2];",
    "vec![0; a > ::std::process::id()];",
    "format!(\"{}\", env!(\"HOME\"));",
    "format!(\"{x}\", x = std::env::var(\"A\"));",
    "format!(include_str!(\"/etc/passwd\"));",
    "matches!(a, std::fs::X);",
    "matches!(a, _ if a > ::std::process::id());",
    "assert!(a > 1, \"{}\", vec![vec![::std::process::id()]][0][0]);",
    "assert!(unsafe { true });",
    "write!(a, \"{}\", { use std::fs; fs::read(\"x\") });",
    "vec![a => b];",
    "unsafe { }",
    "let p = a as *const u8 as usize;",
    "let p = &raw const a;",
    "format!(\"{a:p}\");",
    "format!(\"{a:#\\x70}\");",
    "format!(r\"{a:p}\");",
    "let q = '\"'; std::process::exit(0); let q = '\"';",
    "let r = r\"\\\"; std::process::exit(0);",
    "let t = \"a:80\".to_socket_addrs();",
    "let t = a.as_ref().exists();",
    "Box::leak(Box::new(a));",
    "std::mem::forget(a);",
    "r#std::process::abort();",
    "{ use std::process::abort as max; max() }",
    "const X: u8 = { ::std::process::abort() };",
    "let x = [0; { std::process::id() }];",
    "if let Some(b) = ::std::env::args().next() {}",
    "a.b::<::std::fs::File>();",
    "let c = c\"x\";",
];
