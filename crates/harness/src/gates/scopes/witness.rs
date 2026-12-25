use super::*;
use std::collections::BTreeMap;

pub(super) type Objects = BTreeMap<(String, String), String>;

pub(super) fn referenced_objects(source: &Path, kind: &Kind, observed: &Probe) -> Result<Objects> {
    let mut objects = BTreeMap::new();
    let mut batch = Batch::new(source)?;
    let mut add = |object: &str, kind: &str| -> Result<()> {
        let bytes = batch.read(object, kind)?;
        objects.insert(
            (object.to_owned(), kind.to_owned()),
            blake3::hash(&bytes).to_hex().to_string(),
        );
        Ok(())
    };
    add(&observed.head, "commit")?;
    let selected = if let Kind::Commit(commit) = kind {
        commit.as_str()
    } else {
        observed.head.as_str()
    };
    add(&resolve(source, selected, "tree")?, "tree")?;
    let trees = git(
        source,
        &["ls-tree", "-r", "-t", "--full-tree", "-z", selected],
        None,
    )?;
    for record in trees
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
    {
        let header = record
            .split(|byte| *byte == b'\t')
            .next()
            .ok_or("tree header missing")?;
        let header: Vec<_> = std::str::from_utf8(header)?.split(' ').collect();
        if header.len() != 3 {
            return Err("tree header malformed".into());
        }
        if header[1] == "tree" {
            add(header[2], "tree")?;
        }
    }
    let records = if let Kind::Commit(commit) = kind {
        add(commit, "commit")?;
        tree_records(source, commit)?
    } else {
        observed.entries.clone()
    };
    if *kind != Kind::Working {
        for entry in entries(&records)? {
            add(&entry.object, "blob")?;
        }
    }
    batch.finish()?;
    Ok(objects)
}
