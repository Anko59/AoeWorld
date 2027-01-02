//! What the source of a guest's mind may hold, checked before it is compiled: this file is part
//! of the build script (docs/scale/captains-entry.md).

/// The file's words, without comments and the insides of texts.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Token {
    Word(String),
    Path,
    Text,
    Mark(char),
}

const MACROS: [&str; 9] = [
    "vec",
    "matches",
    "format",
    "write",
    "assert",
    "assert_eq",
    "debug_assert",
    "debug_assert_eq",
    "unreachable",
];
const MODULES: [&str; 15] = [
    "array",
    "cmp",
    "collections",
    "convert",
    "f32",
    "f64",
    "fmt",
    "iter",
    "mem",
    "num",
    "ops",
    "option",
    "result",
    "slice",
    "str",
];
const NUMBERS: [&str; 17] = [
    "bool", "char", "str", "f32", "f64", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16",
    "u32", "u64", "u128", "usize",
];
const ATTRIBUTES: [&str; 5] = ["derive", "default", "inline", "must_use", "allow"];
/// Ways out of the file, memory between two calls, and maps whose order changes with each run.
const REFUSED: [&str; 11] = [
    "unsafe",
    "extern",
    "static",
    "macro_rules",
    "mod",
    "super",
    "async",
    "HashMap",
    "HashSet",
    "hash_map",
    "hash_set",
];
/// These stand before `!` without naming a macro.
const KEYWORDS: [&str; 8] = [
    "if", "while", "match", "return", "in", "break", "else", "move",
];
const LINES: usize = 500;

/// The one sentence that the file starts with, or why it is refused.
pub(crate) fn check(name: &str, source: &str) -> Result<String, String> {
    let named = name.len() <= 30
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !named || ["today", "idle"].contains(&name) {
        return Err("the file name is the mind's name: a to z, 0 to 9 and _, at most 30".into());
    }
    let idea = source
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("//! "))
        .map(str::trim)
        .filter(|idea| !idea.is_empty() && idea.chars().count() <= 160)
        .ok_or("the first line is `//! ` and one sentence of at most 160 letters")?;
    if source.lines().count() > LINES {
        return Err(format!("a mind has at most {LINES} lines"));
    }
    let words = tokens(source)?;
    let word = |i: usize| match words.get(i) {
        Some(Token::Word(word)) => Some(word.as_str()),
        _ => None,
    };
    let mark = |i: usize, c: char| words.get(i) == Some(&Token::Mark(c));
    for (i, token) in words.iter().enumerate() {
        match token {
            Token::Word(w) if REFUSED.contains(&w.as_str()) => {
                return Err(format!("`{w}` is refused"));
            }
            Token::Word(w) if w == "use" => {
                let from = word(i + 1).unwrap_or("");
                let own = from.starts_with(|c: char| c.is_ascii_uppercase());
                if !(own || ["std", "crate"].contains(&from))
                    || words.get(i + 2) != Some(&Token::Path)
                {
                    return Err(format!("`use {from}` is refused"));
                }
            }
            Token::Word(w)
                if mark(i + 1, '!') && ['(', '[', '{'].iter().any(|&c| mark(i + 2, c)) =>
            {
                if !MACROS.contains(&w.as_str()) && !KEYWORDS.contains(&w.as_str()) {
                    return Err(format!("the macro `{w}!` is refused"));
                }
            }
            Token::Mark('#') => {
                let at = if mark(i + 1, '!') { i + 2 } else { i + 1 };
                let kind = word(at + 1).unwrap_or("");
                if !mark(at, '[') || !ATTRIBUTES.contains(&kind) {
                    return Err(format!("the attribute `{kind}` is refused"));
                }
            }
            Token::Mark('*') if matches!(word(i + 1), Some("const" | "mut")) => {
                return Err("raw pointers are refused".into());
            }
            Token::Path => root(&words, i)?,
            _ => {}
        }
    }
    let fixed = words
        .windows(3)
        .any(|w| w == ["pub", "struct", "Mind"].map(|word| Token::Word(word.to_owned())));
    if !fixed {
        return Err("`pub struct Mind` is missing".into());
    }
    Ok(idea.to_owned())
}

/// A path starts at a type, a number, the listed part of `std` or `crate::captain`.
fn root(words: &[Token], i: usize) -> Result<(), String> {
    let before = i.checked_sub(1).map(|at| &words[at]);
    let after = match words.get(i + 1) {
        Some(Token::Word(word)) => word.as_str(),
        _ => "",
    };
    let first = match before {
        Some(Token::Mark('>')) => return Ok(()),
        Some(Token::Word(word)) => word.as_str(),
        _ => return Err("a path that starts with `::` is refused".into()),
    };
    let within = i >= 2 && words[i - 2] == Token::Path;
    let fine = within
        || first.starts_with(|c: char| c.is_ascii_uppercase())
        // `collect::<Vec<_>>()`
        || words.get(i + 1) == Some(&Token::Mark('<'))
        || match first {
            "std" => MODULES.contains(&after),
            "crate" => after == "captain",
            // `use std::cmp;` and then `cmp::max`.
            _ => NUMBERS.contains(&first) || MODULES.contains(&first),
        };
    if fine {
        Ok(())
    } else {
        Err(format!("`{first}::{after}` is refused"))
    }
}

fn tokens(source: &str) -> Result<Vec<Token>, String> {
    let s: Vec<char> = source.chars().collect();
    let at = |i: usize| s.get(i).copied().unwrap_or('\0');
    let mut found = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if c == '/' && at(i + 1) == '/' {
            while i < s.len() && s[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && at(i + 1) == '*' {
            let mut deep = 1;
            i += 2;
            while deep > 0 {
                match (at(i), at(i + 1)) {
                    ('/', '*') => (deep, i) = (deep + 1, i + 2),
                    ('*', '/') => (deep, i) = (deep - 1, i + 2),
                    _ if i >= s.len() => return Err("a comment does not end".into()),
                    _ => i += 1,
                }
            }
        } else if c == '"' || c == '\'' && (at(i + 1) == '\\' || at(i + 2) == '\'') {
            let start = i;
            i += 1;
            while at(i) != c || i == start {
                if i >= s.len() {
                    return Err("a text does not end".into());
                }
                i += if s[i] == '\\' { 2 } else { 1 };
            }
            i += 1;
            let text: String = s[start..i.min(s.len())].iter().collect();
            let address = |part: &str| {
                let form = part.split('}').next().unwrap_or("");
                form.contains(':') && form.ends_with('p')
            };
            if text.split('{').skip(1).any(address) {
                return Err("printing an address is refused".into());
            }
            found.push(Token::Text);
        } else if c == '\'' {
            // A lifetime.
            i += 1;
            while at(i).is_ascii_alphanumeric() || at(i) == '_' {
                i += 1;
            }
        } else if c.is_ascii_alphanumeric() || c == '_' {
            let start = i;
            while at(i).is_ascii_alphanumeric() || at(i) == '_' {
                i += 1;
            }
            let word: String = s[start..i].iter().collect();
            if ["r", "br", "cr"].contains(&word.as_str()) && ['"', '#'].contains(&at(i)) {
                return Err("raw texts and raw names are refused".into());
            }
            found.push(Token::Word(word));
        } else if c == ':' && at(i + 1) == ':' {
            found.push(Token::Path);
            i += 2;
        } else if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii() {
            found.push(Token::Mark(c));
            i += 1;
        } else {
            return Err(format!("`{c}` outside a text or comment is refused"));
        }
    }
    Ok(found)
}
