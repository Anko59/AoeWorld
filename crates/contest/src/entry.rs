//! What the source of a guest's mind may hold, checked before it is compiled: this file is part
//! of the build script (docs/scale/captains-entry.md). What is not listed here is refused.
use proc_macro2::{TokenStream, TokenTree};
use syn::{
    Expr, Item, Lit, Meta, Pat, Path, QSelf, Token, Type, UseTree,
    parse::{ParseStream, Parser},
    punctuated::Punctuated,
    visit::{self, Visit},
};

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
const DERIVES: [&str; 9] = [
    "Debug",
    "Default",
    "Clone",
    "Copy",
    "PartialEq",
    "Eq",
    "PartialOrd",
    "Ord",
    "Hash",
];
/// Ways out of the file, memory between two calls, and maps whose order changes with each run.
/// The last rows are methods of the standard library that ask the disk or the network.
const REFUSED: [&str; 31] = [
    "unsafe",
    "extern",
    "static",
    "Drop",
    "macro_rules",
    "mod",
    "super",
    "async",
    "await",
    "union",
    "HashMap",
    "HashSet",
    "hash_map",
    "hash_set",
    "RandomState",
    "leak",
    "forget",
    "to_socket_addrs",
    "canonicalize",
    "exists",
    "try_exists",
    "is_dir",
    "is_file",
    "is_symlink",
    "metadata",
    "symlink_metadata",
    "read_dir",
    "read_link",
    "asm",
    "global_asm",
    "naked_asm",
];
/// The site refuses to publish a file with one of these (`crates/harness/src/site/guard.rs`).
const MARKERS: [&str; 5] = [
    "\"footprint\"",
    "\"buildings\":[",
    "\"units\":[{",
    "\"package_hash\"",
    "\"pages/",
];
const LINES: usize = 500;

/// The one sentence that the file starts with, or why it is refused. `office` is the module of
/// this crate that the file may name: `captain` or `general`.
pub(crate) fn check(name: &str, source: &str, office: &str) -> Result<String, String> {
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
    for text in [name, idea] {
        // The results hold it between quotation marks.
        let compact: String = format!("\"{text}\"").split_whitespace().collect();
        if let Some(marker) = MARKERS.iter().find(|marker| compact.contains(*marker)) {
            return Err(format!("the name or the sentence holds {marker}"));
        }
    }
    if source.lines().count() > LINES {
        return Err(format!("a mind has at most {LINES} lines"));
    }
    words(source.parse().map_err(|e| format!("not Rust: {e}"))?)?;
    let file = syn::parse_file(source).map_err(|e| format!("not Rust: {e}"))?;
    let mut guard = Guard(Ok(()), office);
    guard.visit_file(&file);
    guard.0?;
    let mind = |item: &Item| {
        matches!(item, Item::Struct(s) if s.ident == "Mind"
            && matches!(s.vis, syn::Visibility::Public(_)))
    };
    if !file.items.iter().any(mind) {
        return Err("`pub struct Mind` is missing".into());
    }
    Ok(idea.to_owned())
}

/// Every word of the file, also inside macros and attributes.
fn words(tokens: TokenStream) -> Result<(), String> {
    let mut lifetime = false;
    for token in tokens {
        let quote = matches!(&token, TokenTree::Punct(p) if p.as_char() == '\'');
        match token {
            TokenTree::Group(group) => words(group.stream())?,
            TokenTree::Ident(word) if !lifetime => {
                let word = word.to_string();
                if REFUSED.contains(&word.as_str()) || word.starts_with("r#") || !word.is_ascii() {
                    return Err(format!("`{word}` is refused"));
                }
            }
            _ => {}
        }
        lifetime = quote;
    }
    Ok(())
}

/// Walks the syntax tree and keeps the first thing that is refused.
struct Guard<'o>(Result<(), String>, &'o str);

impl Guard<'_> {
    fn refuse(&mut self, what: impl std::fmt::Display) {
        if self.0.is_ok() {
            self.0 = Err(format!("{what} is refused"));
        }
    }

    /// A path starts at a type, a number, a listed part of `std` or the office's module.
    fn root(&mut self, absolute: bool, names: &[String]) {
        let second = names.get(1).map_or("", String::as_str);
        let first = names.first().map_or("", String::as_str);
        let fine = match first {
            "std" => MODULES.contains(&second),
            "crate" => second == self.1,
            _ => {
                first.starts_with(|c: char| c.is_ascii_uppercase())
                    || NUMBERS.contains(&first)
                    // `use std::cmp;` and then `cmp::max`.
                    || MODULES.contains(&first)
            }
        };
        if absolute || !fine {
            self.refuse(format_args!(
                "`{}{}`",
                if absolute { "::" } else { "" },
                names.join("::")
            ));
        }
    }

    /// `<T>::name` starts at `T`; `<T as Trait>::name` names a trait as well.
    fn qualified(&mut self, own: Option<&QSelf>, path: &Path) {
        let Some(own) = own else {
            return self.visit_path(path);
        };
        self.visit_type(&own.ty);
        if own.position > 0 {
            self.visit_path(path);
        } else {
            for segment in &path.segments {
                self.visit_path_segment(segment);
            }
        }
    }

    /// Each name that a `use` brings in, by its whole path.
    fn import(&mut self, absolute: bool, before: &[String], tree: &UseTree) {
        let mut names = before.to_vec();
        match tree {
            UseTree::Path(path) => {
                names.push(path.ident.to_string());
                return self.import(absolute, &names, &path.tree);
            }
            UseTree::Group(group) => {
                for tree in &group.items {
                    self.import(absolute, before, tree);
                }
                return;
            }
            UseTree::Name(name) => names.push(name.ident.to_string()),
            UseTree::Rename(name) => names.push(name.ident.to_string()),
            UseTree::Glob(_) => names.push("*".into()),
        }
        if names.len() < 2 {
            self.refuse(format_args!("`use {}`", names.join("::")));
        }
        self.root(absolute, &names);
    }

    fn inside(&mut self, name: &str, tokens: &TokenStream) -> syn::Result<()> {
        if name == "matches" {
            let parts = |input: ParseStream| {
                let value: Expr = input.parse()?;
                input.parse::<Token![,]>()?;
                let pattern = Pat::parse_multi_with_leading_vert(input)?;
                let guard = match input.parse::<Option<Token![if]>>()? {
                    Some(_) => Some(input.parse::<Expr>()?),
                    None => None,
                };
                input.parse::<Option<Token![,]>>()?;
                Ok((value, pattern, guard))
            };
            let (value, pattern, guard) = parts.parse2(tokens.clone())?;
            self.visit_expr(&value);
            self.visit_pat(&pattern);
            if let Some(guard) = guard {
                self.visit_expr(&guard);
            }
            return Ok(());
        }
        let list = |input: ParseStream| {
            let first: Expr = match input.is_empty() {
                true => return Ok(Vec::new()),
                false => input.parse()?,
            };
            let mut all = vec![first];
            if input.parse::<Option<Token![;]>>()?.is_some() {
                all.push(input.parse()?);
            } else if input.parse::<Option<Token![,]>>()?.is_some() {
                all.extend(Punctuated::<Expr, Token![,]>::parse_terminated(input)?);
            }
            Ok(all)
        };
        for value in list.parse2(tokens.clone())? {
            self.visit_expr(&value);
        }
        Ok(())
    }
}

impl<'a> Visit<'a> for Guard<'_> {
    fn visit_path(&mut self, path: &'a Path) {
        let names: Vec<_> = path.segments.iter().map(|s| s.ident.to_string()).collect();
        if path.leading_colon.is_some() || names.len() > 1 {
            self.root(path.leading_colon.is_some(), &names);
        }
        visit::visit_path(self, path);
    }

    fn visit_expr_path(&mut self, it: &'a syn::ExprPath) {
        it.attrs.iter().for_each(|a| self.visit_attribute(a));
        self.qualified(it.qself.as_ref(), &it.path);
    }

    fn visit_type_path(&mut self, it: &'a syn::TypePath) {
        self.qualified(it.qself.as_ref(), &it.path);
    }

    fn visit_expr_struct(&mut self, it: &'a syn::ExprStruct) {
        it.attrs.iter().for_each(|a| self.visit_attribute(a));
        self.qualified(it.qself.as_ref(), &it.path);
        it.fields.iter().for_each(|f| self.visit_field_value(f));
        if let Some(rest) = &it.rest {
            self.visit_expr(rest);
        }
    }

    fn visit_pat_struct(&mut self, it: &'a syn::PatStruct) {
        it.attrs.iter().for_each(|a| self.visit_attribute(a));
        self.qualified(it.qself.as_ref(), &it.path);
        it.fields.iter().for_each(|f| self.visit_field_pat(f));
    }

    fn visit_pat_tuple_struct(&mut self, it: &'a syn::PatTupleStruct) {
        it.attrs.iter().for_each(|a| self.visit_attribute(a));
        self.qualified(it.qself.as_ref(), &it.path);
        it.elems.iter().for_each(|p| self.visit_pat(p));
    }

    fn visit_item_use(&mut self, it: &'a syn::ItemUse) {
        it.attrs.iter().for_each(|a| self.visit_attribute(a));
        self.visit_visibility(&it.vis);
        self.import(it.leading_colon.is_some(), &[], &it.tree);
    }

    fn visit_item(&mut self, item: &'a Item) {
        match item {
            Item::Const(_)
            | Item::Enum(_)
            | Item::Fn(_)
            | Item::Impl(_)
            | Item::Struct(_)
            | Item::Trait(_)
            | Item::Type(_)
            | Item::Use(_) => visit::visit_item(self, item),
            _ => self.refuse("an item that is no constant, type, trait, function or `use`"),
        }
    }

    fn visit_expr(&mut self, it: &'a Expr) {
        match it {
            Expr::Async(_)
            | Expr::Await(_)
            | Expr::RawAddr(_)
            | Expr::TryBlock(_)
            | Expr::Unsafe(_)
            | Expr::Verbatim(_)
            | Expr::Yield(_) => self.refuse("unsafe, asynchronous or unknown code"),
            _ => visit::visit_expr(self, it),
        }
    }

    fn visit_type(&mut self, it: &'a Type) {
        match it {
            Type::Ptr(_) => self.refuse("a raw pointer"),
            _ => visit::visit_type(self, it),
        }
    }

    fn visit_attribute(&mut self, it: &'a syn::Attribute) {
        let name = it.path().get_ident().map(ToString::to_string);
        let listed = |allowed: &dyn Fn(&Path) -> bool| {
            it.parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)
                .is_ok_and(|all| all.iter().all(allowed))
        };
        let fine = match (name.as_deref(), &it.meta) {
            (Some("doc"), Meta::NameValue(text)) => {
                matches!(&text.value, Expr::Lit(text) if matches!(text.lit, Lit::Str(_)))
            }
            (Some("default" | "inline" | "must_use"), Meta::Path(_)) => true,
            (Some("derive"), _) => listed(&|path| DERIVES.iter().any(|d| path.is_ident(d))),
            (Some("allow"), _) => listed(&|path| {
                let first = path.segments.first().map(|s| s.ident.to_string());
                path.is_ident("dead_code")
                    || first.is_some_and(|f| f == "clippy" || f.starts_with("unused"))
            }),
            _ => false,
        };
        if !fine {
            self.refuse(format_args!("the attribute `{}`", name.unwrap_or_default()));
        }
    }

    fn visit_macro(&mut self, it: &'a syn::Macro) {
        let name = it.path.get_ident().map(ToString::to_string);
        let known = name.as_deref().filter(|name| MACROS.contains(name));
        if known.is_none_or(|name| self.inside(name, &it.tokens).is_err()) {
            let name = name.unwrap_or_default();
            self.refuse(format_args!("the macro `{name}!` with this content"));
        }
    }

    fn visit_lit(&mut self, it: &'a Lit) {
        if let Lit::Str(text) = it {
            let address = |part: &str| {
                let form = part.split('}').next().unwrap_or("").trim_end();
                form.contains(':') && form.ends_with('p')
            };
            if text.value().split('{').skip(1).any(address) {
                self.refuse("printing an address");
            }
        }
        if matches!(it, Lit::Verbatim(_) | Lit::CStr(_)) {
            self.refuse("this kind of text");
        }
    }

    /// Reached only by what the parser does not know: macros and attributes are read above.
    fn visit_token_stream(&mut self, _: &'a TokenStream) {
        self.refuse("code that the check cannot read");
    }
}
