//! Keeps the selection of harness files honest: a file that code of a job (or of the selector)
//! uses must select at least the jobs of its user, else a change to it would skip the job that
//! runs it. The graph is read from the sources (`use` trees and paths, through re-exports); a
//! module the job's entry point reaches only through a macro argument or a glob import is not
//! seen, so the rules' `jobs` lists stay the reviewed source of truth.
use super::{rules::Class, *};
use std::collections::BTreeMap;
use syn::{ItemMod, UseTree, visit::Visit};

const SRC: &str = "crates/harness/src";

type Files = BTreeMap<String, syn::File>;

fn load(dir: &Path, base: &Path, files: &mut Files) {
    for entry in std::fs::read_dir(dir).expect("read dir").flatten() {
        let path = entry.path();
        let name = path
            .strip_prefix(base)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        if path.is_dir() {
            if !name.ends_with("tests") && !name.starts_with("fixtures") {
                load(&path, base, files);
            }
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            let text = std::fs::read_to_string(&path).expect("read source");
            files.insert(name, syn::parse_file(&text).expect("parse source"));
        }
    }
}

/// The module path of a file: `a/b/mod.rs` and `a/b.rs` are both `[a, b]`.
fn module(file: &str) -> Vec<String> {
    let mut parts: Vec<String> = file
        .trim_end_matches(".rs")
        .split('/')
        .map(str::to_owned)
        .collect();
    if parts.last().is_some_and(|p| p == "mod" || p == "main") {
        parts.pop();
    }
    parts
}

/// The deepest file a module path names, and the segments left after it.
fn find<'a>(files: &Files, segments: &'a [String]) -> Option<(String, &'a [String])> {
    (0..=segments.len()).rev().find_map(|n| {
        let joined = segments[..n].join("/");
        let candidates = if n == 0 {
            vec!["main.rs".to_owned()]
        } else {
            vec![format!("{joined}.rs"), format!("{joined}/mod.rs")]
        };
        candidates
            .into_iter()
            .find(|c| files.contains_key(c))
            .map(|c| (c, &segments[n..]))
    })
}

fn flatten(tree: &UseTree, prefix: &[String], out: &mut Vec<(String, Vec<String>)>) {
    let with = |name: String| [prefix, &[name][..]].concat();
    match tree {
        UseTree::Path(p) => flatten(&p.tree, &with(p.ident.to_string()), out),
        UseTree::Name(n) if n.ident == "self" => {
            out.push((prefix.last().cloned().unwrap_or_default(), prefix.to_vec()))
        }
        UseTree::Name(n) => out.push((n.ident.to_string(), with(n.ident.to_string()))),
        UseTree::Rename(r) => out.push((r.rename.to_string(), with(r.ident.to_string()))),
        UseTree::Group(g) => g.items.iter().for_each(|t| flatten(t, prefix, out)),
        UseTree::Glob(_) => {}
    }
}

/// Every path a file names, as written, with the `use` aliases of the file.
#[derive(Default)]
struct Paths {
    used: Vec<Vec<String>>,
    aliases: BTreeMap<String, Vec<String>>,
}

fn is_test(attrs: &[syn::Attribute]) -> bool {
    attrs
        .iter()
        .any(|a| a.path().is_ident("test") || a.path().is_ident("cfg") && quote_test(a))
}

fn quote_test(attribute: &syn::Attribute) -> bool {
    attribute
        .meta
        .require_list()
        .is_ok_and(|l| l.tokens.to_string() == "test")
}

impl<'ast> Visit<'ast> for Paths {
    fn visit_item_mod(&mut self, item: &'ast ItemMod) {
        if !is_test(&item.attrs) {
            syn::visit::visit_item_mod(self, item);
        }
    }
    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        if !is_test(&item.attrs) {
            syn::visit::visit_item_fn(self, item);
        }
    }
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        let mut found = Vec::new();
        flatten(&item.tree, &[], &mut found);
        for (alias, path) in found {
            self.used.push(path.clone());
            self.aliases.insert(alias, path);
        }
    }
    fn visit_path(&mut self, path: &'ast syn::Path) {
        self.used
            .push(path.segments.iter().map(|s| s.ident.to_string()).collect());
        syn::visit::visit_path(self, path);
    }
    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        // `format!("{}", crate::a::b(..))`: the arguments are tokens, not syntax.
        let text = mac.tokens.to_string().replace(' ', "");
        for word in text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':')) {
            if word.contains("::") {
                self.used.push(
                    word.split("::")
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect(),
                );
            }
        }
    }
}

struct Graph<'a> {
    files: &'a Files,
    aliases: BTreeMap<&'a str, BTreeMap<String, Vec<String>>>,
}

impl Graph<'_> {
    /// Where a path written in `file` leads, through the re-exports of the files it crosses.
    fn resolve(&self, file: &str, path: &[String]) -> Option<String> {
        let first = path.first()?;
        let expanded = match self.aliases[file].get(first) {
            Some(target) if !["crate", "self", "super"].contains(&first.as_str()) => {
                [target.clone(), path[1..].to_vec()].concat()
            }
            _ => path.to_vec(),
        };
        self.follow(&self.absolute_in(file, &expanded)?, 0)
    }

    fn follow(&self, absolute: &[String], depth: usize) -> Option<String> {
        let (file, rest) = find(self.files, absolute)?;
        if let Some(next) = rest.first()
            && depth < 6
            && let Some(target) = self.aliases[file.as_str()].get(next)
        {
            let target = self.absolute_in(&file, target)?;
            if find(self.files, &target).is_some_and(|(f, _)| f != file) {
                return self.follow(&[target, rest[1..].to_vec()].concat(), depth + 1);
            }
        }
        Some(file)
    }

    fn absolute_in(&self, file: &str, path: &[String]) -> Option<Vec<String>> {
        let own = module(file);
        Some(match path.first()?.as_str() {
            "crate" => path[1..].to_vec(),
            "self" => [own, path[1..].to_vec()].concat(),
            "super" => {
                let ups = path.iter().take_while(|s| *s == "super").count();
                [
                    own[..own.len().checked_sub(ups)?].to_vec(),
                    path[ups..].to_vec(),
                ]
                .concat()
            }
            _ => [own, path.to_vec()].concat(),
        })
    }
}

/// The jobs a harness file selects. A file every job depends on lists them all.
fn selects(rules: &Rules, file: &str) -> BTreeSet<String> {
    match rules.classify(&format!("{SRC}/{file}"), |_| Some("aoe-harness".into())) {
        Class::Crate { jobs, .. } => jobs.into_iter().collect(),
        other => panic!("{file} must select jobs, not {other:?}"),
    }
}

#[test]
fn a_file_a_job_uses_selects_that_job() {
    let mut files = Files::new();
    load(&root().join(SRC), &root().join(SRC), &mut files);
    let mut visited = BTreeMap::new();
    for (name, ast) in &files {
        let mut paths = Paths::default();
        paths.visit_file(ast);
        visited.insert(name.as_str(), paths);
    }
    let graph = Graph {
        files: &files,
        aliases: visited
            .iter()
            .map(|(n, p)| (*n, p.aliases.clone()))
            .collect(),
    };
    let rules = rules();
    let mut problems = Vec::new();
    for (user, paths) in &visited {
        // The command files of `gates` and `timeline` hold subcommands no job runs.
        if ["gates.rs", "timeline/mod.rs"].contains(user) {
            continue;
        }
        let wants = selects(&rules, user);
        if wants.is_empty() {
            continue;
        }
        for path in &paths.used {
            let Some(used) = graph.resolve(user, path) else {
                continue;
            };
            // The command enum and dispatch of `ship` and the crate root hold every subcommand, not
            // the items their children share.
            let hub = used == "main.rs" || used == "ship/mod.rs";
            // A job's own module reads the items its parent module shares (a type, a constant);
            // the files every job runs through are held to the parents too.
            let parent = module(user).starts_with(&module(&used)) && wants.len() < 5;
            if used == *user || hub || parent || used.starts_with("cli/") {
                continue;
            }
            // Plumbing is proven by the unit tests and the push to dev, not by every job.
            let plumbing = rules
                .harness_modules
                .iter()
                .find(|m| crate::gates::select::rules::any(&m.globs, &format!("{SRC}/{used}")))
                .is_some_and(|m| m.jobs.is_empty() && m.globs != ["crates/harness/**"]);
            if plumbing {
                continue;
            }
            let has = selects(&rules, &used);
            if !wants.is_subset(&has) {
                problems.push(format!(
                    "{user} (jobs {wants:?}) uses {used} (jobs {has:?})"
                ));
            }
        }
    }
    problems.sort();
    problems.dedup();
    assert!(
        problems.is_empty(),
        "a file a job's code uses must select that job: add it to the rule of its user in gates/ci-rules.json\n{}",
        problems.join("\n")
    );
}

#[test]
fn ship_files_and_the_plumbing_of_every_job_run_the_unit_tests_only() {
    let rules = rules();
    assert!(selects(&rules, "ship/recheck/mod.rs").is_empty());
    assert!(selects(&rules, "ship/git.rs").is_empty());
}
