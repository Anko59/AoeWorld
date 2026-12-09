//! The `gh` calls plans make, behind one function so tests fake them: the
//! arguments and standard input in, the output out.
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;
/// `gh <args>` with the text sent on standard input, if any.
pub(crate) type Gh<'a> = &'a dyn Fn(&[&str], Option<&str>) -> Result<String>;

/// The real `gh`, pinned to `origin`'s repository.
pub(crate) fn real(root: &Path) -> Result<impl Fn(&[&str], Option<&str>) -> Result<String>> {
    use std::io::Write as _;
    let (host, repository) =
        crate::ship::git::origin_host_repository(root).map_err(|e| e.to_string())?;
    let repo = format!("{host}/{repository}");
    let root = root.to_path_buf();
    Ok(move |args: &[&str], input: Option<&str>| {
        let mut child = crate::ship::gh_command()?
            .current_dir(&root)
            .args(args)
            .args(["--repo", &repo])
            .env_remove("GH_HOST")
            .env_remove("GH_REPO")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(input.unwrap_or("").as_bytes())
                .map_err(|e| e.to_string())?;
        }
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(format!(
                "gh {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    })
}

/// Makes sure the label exists, then puts it on issue `number`.
pub(crate) fn add_label(gh: Gh<'_>, number: u64, label: &str, color: &str) -> Result<()> {
    gh(
        &["label", "create", label, "--force", "--color", color],
        None,
    )?;
    gh(
        &["issue", "edit", &number.to_string(), "--add-label", label],
        None,
    )?;
    Ok(())
}

/// Comments `body` on issue `number`.
pub(crate) fn comment(gh: Gh<'_>, number: u64, body: &str) -> Result<()> {
    gh(
        &["issue", "comment", &number.to_string(), "--body-file", "-"],
        Some(body),
    )?;
    Ok(())
}

/// Replaces the body of issue `number`.
pub(crate) fn edit_body(gh: Gh<'_>, number: u64, body: &str) -> Result<()> {
    gh(
        &["issue", "edit", &number.to_string(), "--body-file", "-"],
        Some(body),
    )?;
    Ok(())
}
