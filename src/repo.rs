use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::config::Config;

pub struct Repository {
    pub name: String,
    pub root: PathBuf,
}

fn git(path: &Path, args: &[&str]) -> Result<Output, String> {
    Command::new("git")
        .current_dir(path)
        .args(args)
        .output()
        .map_err(|error| format!("cannot run git in {}: {error}", path.display()))
}

fn checked_git(path: &Path, args: &[&str]) -> Result<Output, String> {
    let output = git(path, args)?;
    if !output.status.success() {
        return Err(format!(
            "git failed in {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output)
}

fn git_root(path: &Path) -> Result<Option<PathBuf>, String> {
    let output = git(path, &["rev-parse", "--show-toplevel"])?;
    if !output.status.success() {
        return Ok(None);
    }
    let root = String::from_utf8(output.stdout)
        .map_err(|_| "Git repository path is not UTF-8".to_string())?;
    let root = PathBuf::from(root.trim_end_matches('\n'));
    root.canonicalize()
        .map(Some)
        .map_err(|error| format!("cannot resolve {}: {error}", root.display()))
}

pub fn discover() -> Result<Vec<Repository>, String> {
    let current = std::env::current_dir()
        .map_err(|error| format!("cannot determine current directory: {error}"))?;
    let root = git_root(&current)?.ok_or("run cargo ci from the CI repository")?;
    let config = Config::load(&root)?;
    let workspace = root
        .parent()
        .ok_or("CI repository has no parent directory")?;
    let mut repositories = Vec::new();
    for name in config.repositories {
        let path = workspace.join(&name);
        if !path.is_dir() {
            continue;
        }
        let canonical = path
            .canonicalize()
            .map_err(|error| format!("cannot resolve {}: {error}", path.display()))?;
        if canonical != path || git_root(&path)?.as_ref() != Some(&canonical) {
            continue;
        }
        let manifest = path.join(".ci/manifest.toml");
        if !manifest.is_file() {
            continue;
        }
        let resolved = manifest
            .canonicalize()
            .map_err(|error| format!("cannot resolve {}: {error}", manifest.display()))?;
        if !resolved.starts_with(&canonical) {
            return Err(format!(
                "{} points outside its repository",
                manifest.display()
            ));
        }
        repositories.push(Repository {
            name,
            root: canonical,
        });
    }
    Ok(repositories)
}

impl Repository {
    pub fn changed(&self, base: Option<&str>) -> Result<Vec<String>, String> {
        let revision = format!("{}^{{commit}}", base.unwrap_or("HEAD"));
        let resolved = git(
            &self.root,
            &["rev-parse", "--verify", "--end-of-options", &revision],
        )?;
        let mut files = BTreeSet::new();
        if resolved.status.success() {
            let hash = String::from_utf8(resolved.stdout)
                .map_err(|_| "Git revision is not UTF-8".to_string())?;
            let result = checked_git(
                &self.root,
                &[
                    "diff",
                    "--name-only",
                    "-z",
                    "--no-renames",
                    hash.trim(),
                    "--",
                ],
            )?;
            collect_paths(&result.stdout, &mut files)?;
        } else if base.is_none() {
            // An unborn HEAD has no tree to compare against.
            let result = checked_git(&self.root, &["ls-files", "--cached", "-z"])?;
            collect_paths(&result.stdout, &mut files)?;
        } else {
            return Err(format!(
                "{}: invalid base revision {}",
                self.name,
                base.unwrap_or_default()
            ));
        }
        let untracked = checked_git(
            &self.root,
            &["ls-files", "--others", "--exclude-standard", "-z"],
        )?;
        collect_paths(&untracked.stdout, &mut files)?;
        Ok(files.into_iter().collect())
    }
}

fn collect_paths(data: &[u8], files: &mut BTreeSet<String>) -> Result<(), String> {
    let text = std::str::from_utf8(data).map_err(|_| "Git path is not UTF-8".to_string())?;
    files.extend(
        text.split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_string),
    );
    Ok(())
}
