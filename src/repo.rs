use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::config::Config;
use crate::manifest::{self, Action};

/// The directory that holds the CI repository and the ones beside it.
pub struct Workspace {
    /// Every name in config.toml, whether or not the repository is there.
    names: Vec<String>,
    pub repositories: Vec<Repository>,
}

pub struct Repository {
    pub name: String,
    pub root: PathBuf,
    local_git_env: Vec<String>,
    actions: OnceCell<Vec<Action>>,
}

fn local_git_environment() -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .args(["rev-parse", "--local-env-vars"])
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cannot list Git environment variables: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let names = String::from_utf8(output.stdout)
        .map_err(|_| "Git environment variable names are not UTF-8".to_string())?;
    Ok(names.lines().map(str::to_string).collect())
}

fn command_at(path: &Path, program: &str, local_git_env: &[String]) -> Command {
    let mut command = Command::new(program);
    command.current_dir(path);
    // Git hooks export variables that address their own repository.
    for name in local_git_env {
        command.env_remove(name);
    }
    command
}

fn git(path: &Path, args: &[&str], local_git_env: &[String]) -> Result<Output, String> {
    command_at(path, "git", local_git_env)
        .args(args)
        .output()
        .map_err(|error| format!("cannot run git in {}: {error}", path.display()))
}

fn checked_git(path: &Path, args: &[&str], local_git_env: &[String]) -> Result<Output, String> {
    let output = git(path, args, local_git_env)?;
    if !output.status.success() {
        return Err(format!(
            "git failed in {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output)
}

fn git_root(path: &Path, local_git_env: &[String]) -> Result<Option<PathBuf>, String> {
    let output = git(path, &["rev-parse", "--show-toplevel"], local_git_env)?;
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

impl Workspace {
    pub fn discover() -> Result<Self, String> {
        let current = std::env::current_dir()
            .map_err(|error| format!("cannot determine current directory: {error}"))?;
        let local_git_env = local_git_environment()?;
        let root =
            git_root(&current, &local_git_env)?.ok_or("run cargo ci from the CI repository")?;
        let config = Config::load(&root)?;
        let workspace = root
            .parent()
            .ok_or("CI repository has no parent directory")?;
        let mut repositories = Vec::new();
        for name in &config.repositories {
            let path = workspace.join(name);
            if !path.is_dir() {
                continue;
            }
            let canonical = path
                .canonicalize()
                .map_err(|error| format!("cannot resolve {}: {error}", path.display()))?;
            if canonical != path || git_root(&path, &local_git_env)?.as_ref() != Some(&canonical) {
                continue;
            }
            let manifest = path.join(".ci/manifest.toml");
            match fs::symlink_metadata(&manifest) {
                Ok(metadata) if metadata.is_file() => {}
                Ok(_) => return Err(format!("{} must be a regular file", manifest.display())),
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(format!("cannot inspect {}: {error}", manifest.display()));
                }
            }
            let resolved = manifest
                .canonicalize()
                .map_err(|error| format!("cannot resolve {}: {error}", manifest.display()))?;
            if resolved != manifest {
                return Err(format!(
                    "{} must not resolve through a symbolic link",
                    manifest.display()
                ));
            }
            repositories.push(Repository {
                name: name.clone(),
                root: canonical,
                local_git_env: local_git_env.clone(),
                actions: OnceCell::new(),
            });
        }
        Ok(Self {
            names: config.repositories,
            repositories,
        })
    }

    pub fn repository(&self, name: &str) -> Option<&Repository> {
        self.repositories
            .iter()
            .find(|repository| repository.name == name)
    }

    /// The actions of a repository, read from its manifest on first use.
    pub fn actions<'a>(&self, repository: &'a Repository) -> Result<&'a [Action], String> {
        if let Some(actions) = repository.actions.get() {
            return Ok(actions);
        }
        let actions = manifest::load(&repository.root, &self.names)?;
        Ok(repository.actions.get_or_init(|| actions))
    }
}

impl Repository {
    pub fn command(&self, program: &str) -> Command {
        command_at(&self.root, program, &self.local_git_env)
    }

    pub fn changed(&self, base: Option<&str>) -> Result<Vec<String>, String> {
        let revision = format!("{}^{{commit}}", base.unwrap_or("HEAD"));
        let resolved = git(
            &self.root,
            &["rev-parse", "--verify", "--end-of-options", &revision],
            &self.local_git_env,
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
                &self.local_git_env,
            )?;
            collect_paths(&result.stdout, &mut files)?;
        } else if base.is_none() {
            // An unborn HEAD has no tree to compare against.
            let result = checked_git(
                &self.root,
                &["ls-files", "--cached", "-z"],
                &self.local_git_env,
            )?;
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
            &self.local_git_env,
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
