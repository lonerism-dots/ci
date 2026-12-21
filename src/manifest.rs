use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use globset::{GlobBuilder, GlobMatcher};
use serde::{Deserialize, Serialize};

use crate::cli::Operation;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    version: u32,
    #[serde(default)]
    checks: BTreeMap<String, Target>,
    #[serde(default)]
    tests: BTreeMap<String, Target>,
    #[serde(default)]
    builds: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub command: String,
    pub description: Option<String>,
    workflow: Option<Workflow>,
    paths: Option<Vec<String>>,
    #[serde(default)]
    pub filter: bool,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Workflow {
    Format,
    Lint,
    Test,
    Build,
    Local,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub command: String,
}

struct PathRule {
    include: bool,
    matcher: GlobMatcher,
}

fn path_rules(paths: &[String]) -> Result<Vec<PathRule>, String> {
    if paths.is_empty() || paths.iter().all(|pattern| pattern.starts_with('!')) {
        return Err("paths requires at least one inclusion pattern".into());
    }

    paths
        .iter()
        .map(|pattern| {
            let (include, pattern) = match pattern.strip_prefix('!') {
                Some(pattern) => (false, pattern),
                None => (true, pattern.as_str()),
            };
            let pattern = pattern.trim_start_matches("./");
            if pattern.is_empty()
                || pattern.starts_with('/')
                || pattern.split('/').any(|part| matches!(part, "." | ".."))
            {
                return Err(format!("invalid relative path pattern {pattern:?}"));
            }
            let matcher = GlobBuilder::new(pattern)
                .literal_separator(true)
                .build()
                .map_err(|error| format!("invalid path pattern {pattern:?}: {error}"))?
                .compile_matcher();
            Ok(PathRule { include, matcher })
        })
        .collect()
}

impl Manifest {
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = root.join(".ci/manifest.toml");
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let manifest: Self =
            toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        if manifest.version != 1 {
            return Err(format!(
                "{}: unsupported manifest version {}",
                path.display(),
                manifest.version
            ));
        }
        if Operation::runnable()
            .into_iter()
            .all(|operation| manifest.targets(operation).is_empty())
        {
            return Err(format!("{}: manifest contains no targets", path.display()));
        }
        for operation in Operation::runnable() {
            for (name, target) in manifest.targets(operation) {
                target.validate(operation, name).map_err(|error| {
                    format!("{}: {}.{name}: {error}", path.display(), operation.plural())
                })?;
            }
        }
        Ok(manifest)
    }

    pub fn targets(&self, operation: Operation) -> &BTreeMap<String, Target> {
        match operation {
            Operation::Check => &self.checks,
            Operation::Test => &self.tests,
            Operation::Build => &self.builds,
            Operation::Query => unreachable!("query has no target category"),
        }
    }
}

impl Target {
    pub fn workflow(&self, operation: Operation) -> Workflow {
        self.workflow.unwrap_or(match operation {
            Operation::Check => Workflow::Lint,
            Operation::Test => Workflow::Test,
            Operation::Build => Workflow::Build,
            Operation::Query => unreachable!("query has no workflow"),
        })
    }

    fn validate(&self, operation: Operation, name: &str) -> Result<(), String> {
        if name.is_empty()
            || name.contains('/')
            || name.starts_with('-')
            || name.chars().any(char::is_whitespace)
        {
            return Err("invalid target name".into());
        }
        if self.command.trim().is_empty() {
            return Err("command is empty".into());
        }
        if self.filter && operation != Operation::Test {
            return Err("filter is only available for tests".into());
        }
        if !self.profiles.is_empty() && operation != Operation::Build {
            return Err("profiles are only available for builds".into());
        }
        for (name, profile) in &self.profiles {
            if name.trim().is_empty() || profile.command.trim().is_empty() {
                return Err("profile name or command is empty".into());
            }
        }
        if let Some(paths) = &self.paths {
            path_rules(paths)?;
        }
        Ok(())
    }

    pub fn affected(&self, changed: &[String]) -> Result<bool, String> {
        if changed.iter().any(|path| path.starts_with(".ci/")) {
            return Ok(true);
        }
        let Some(paths) = &self.paths else {
            return Ok(true);
        };
        let rules = path_rules(paths)?;
        Ok(changed.iter().any(|path| {
            rules
                .iter()
                .rfind(|rule| rule.matcher.is_match(path))
                .is_some_and(|rule| rule.include)
        }))
    }
}

#[cfg(test)]
mod tests;
