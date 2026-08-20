use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

/// Run `git diff` and return the unified diff text.
///
/// `extra_args` is appended after the default flags so later we can pass
/// `--cached`, `HEAD`, file paths, etc. without changing the call site much.
pub fn run_git_diff(extra_args: &[String]) -> Result<String> {
    run_git_diff_in(None, extra_args)
}

/// Same as [`run_git_diff`], optionally running in `cwd` instead of the process directory.
pub(crate) fn run_git_diff_in(cwd: Option<&Path>, extra_args: &[String]) -> Result<String> {
    // TODO: later support --cached, HEAD, and arbitrary git diff args.
    let mut cmd = Command::new("git");
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let output = cmd
        .args(["diff", "--no-color", "--no-ext-diff"])
        .args(extra_args)
        .output()
        .context("failed to run git (is git installed and on PATH?)")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr = stderr.trim();
        if stderr.is_empty() {
            bail!("git diff failed with status {}", output.status);
        }
        bail!("{stderr}");
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;

    use crate::diff::parse_unified_diff;

    fn git_in(dir: &Path, args: &[&str]) {
        let output = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("failed to run git (is git installed and on PATH?)");
        assert!(
            output.status.success(),
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn git_available() -> bool {
        Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|output| output.status.success())
    }

    #[test]
    fn no_args_reads_unstaged_working_tree_diff() {
        if !git_available() {
            eprintln!("skipping test: git not found on PATH");
            return;
        }

        let dir = tempfile::tempdir().expect("temp dir");
        let dir = dir.path();

        git_in(dir, &["init", "-b", "main"]);
        git_in(dir, &["config", "user.name", "ilgi-test"]);
        git_in(dir, &["config", "user.email", "ilgi-test@example.com"]);

        fs::write(dir.join("hello.txt"), "hello\n").expect("write hello.txt");
        git_in(dir, &["add", "hello.txt"]);
        git_in(dir, &["commit", "-m", "initial"]);

        fs::write(dir.join("hello.txt"), "world\n").expect("overwrite hello.txt");

        let diff = run_git_diff_in(Some(dir), &[]).expect("git diff with no extra args");
        assert!(
            diff.contains("diff --git"),
            "expected unified diff header, got:\n{diff}"
        );
        assert!(
            diff.contains("hello.txt"),
            "expected hello.txt in diff, got:\n{diff}"
        );
        assert!(
            diff.contains("-hello"),
            "expected deleted hello line, got:\n{diff}"
        );
        assert!(
            diff.contains("+world"),
            "expected added world line, got:\n{diff}"
        );

        let files = parse_unified_diff(&diff);
        assert_eq!(files.len(), 1, "expected one changed file, got {files:?}");
        assert_eq!(files[0].path, "hello.txt");
        assert_eq!(files[0].added, 1);
        assert_eq!(files[0].removed, 1);
    }
}
