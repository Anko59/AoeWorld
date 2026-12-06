use super::Result;
use std::path::Path;

pub(super) fn sampling_arguments(directory: Option<&Path>) -> Result<Vec<String>> {
    let Some(directory) = directory.filter(|path| !path.as_os_str().is_empty()) else {
        return Ok(Vec::new());
    };
    let canonical = directory
        .canonicalize()
        .map_err(|error| format!("AOE_SAMPLING_PROFILE {}: {error}", directory.display()))?;
    if !canonical.is_dir() {
        return Err(format!(
            "AOE_SAMPLING_PROFILE {} is not a directory",
            canonical.display()
        )
        .into());
    }
    let path = canonical.to_str().ok_or("non-UTF-8 AOE_SAMPLING_PROFILE")?;
    // Docker parses the argument as CSV. Quote both path fields.
    let quoted = path.replace('"', "\"\"");
    Ok(vec![
        "-e".to_owned(),
        format!("AOE_SAMPLING_PROFILE={path}"),
        "--mount".to_owned(),
        format!("type=bind,\"source={quoted}\",\"target={quoted}\""),
    ])
}
