use std::fs;
use std::path::Path;

use globset::{GlobBuilder, GlobMatcher};
use serde::Deserialize;
use toml::Table;

pub struct Action {
    pub name: String,
    pub description: Option<String>,
    pub command: String,
    pub paths: Option<Vec<PathRule>>,
    pub filter: bool,
    pub stream: bool,
    pub manual: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fields {
    description: Option<String>,
    command: String,
    paths: Option<Vec<String>>,
    #[serde(default)]
    filter: bool,
    #[serde(default)]
    stream: bool,
    #[serde(default)]
    manual: bool,
}

pub struct PathRule {
    pub pattern: String,
    include: bool,
    matcher: GlobMatcher,
}

impl PathRule {
    fn new(pattern: String) -> Result<Self, String> {
        let (include, path) = match pattern.strip_prefix('!') {
            Some(path) => (false, path),
            None => (true, pattern.as_str()),
        };
        let path = path.strip_prefix("./").unwrap_or(path);
        if path.is_empty() || path.split('/').any(|part| matches!(part, "" | "." | "..")) {
            return Err(format!("invalid relative path pattern '{pattern}'"));
        }
        let matcher = GlobBuilder::new(path)
            .literal_separator(true)
            .build()
            .map_err(|error| format!("invalid path pattern '{pattern}': {error}"))?
            .compile_matcher();
        Ok(Self {
            include,
            matcher,
            pattern,
        })
    }
}

fn path_rules(patterns: Vec<String>) -> Result<Vec<PathRule>, String> {
    let rules = patterns
        .into_iter()
        .map(PathRule::new)
        .collect::<Result<Vec<_>, _>>()?;
    if !rules.iter().any(|rule| rule.include) {
        return Err("paths needs at least one pattern without '!'".into());
    }
    Ok(rules)
}

fn valid_name(name: &str) -> bool {
    !name.starts_with('-')
        && !name.is_empty()
        && name
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_'))
}

impl Action {
    fn new(name: &str, fields: Fields) -> Result<Self, String> {
        if fields.command.trim().is_empty() {
            return Err("command is empty".into());
        }
        Ok(Self {
            name: name.into(),
            description: fields.description,
            command: fields.command,
            paths: fields.paths.map(path_rules).transpose()?,
            filter: fields.filter,
            stream: fields.stream,
            manual: fields.manual,
        })
    }

    pub fn affected(&self, changed: &[String]) -> bool {
        let Some(rules) = &self.paths else {
            return true;
        };
        changed.iter().any(|path| {
            path.starts_with(".ci/")
                || rules
                    .iter()
                    .rfind(|rule| rule.matcher.is_match(path))
                    .is_some_and(|rule| rule.include)
        })
    }
}

/// Reads the actions of the repository at `root`, in manifest order.
/// `repositories` are the names an action may not take.
pub fn load(root: &Path, repositories: &[String]) -> Result<Vec<Action>, String> {
    let path = root.join(".ci/manifest.toml");
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    parse(&text, repositories).map_err(|error| format!("{}: {error}", path.display()))
}

fn parse(text: &str, repositories: &[String]) -> Result<Vec<Action>, String> {
    let document: Table = toml::from_str(text).map_err(|error| error.to_string())?;
    match document.get("version").map(|version| version.as_integer()) {
        Some(Some(2)) => {}
        Some(Some(version)) => return Err(format!("unsupported manifest version {version}")),
        _ => return Err("version must be an integer".into()),
    }

    let mut actions = Vec::new();
    for (name, value) in document {
        if name == "version" {
            continue;
        }
        if !valid_name(&name) {
            return Err(format!(
                "invalid action name '{name}' (use letters, digits, '-' and '_')"
            ));
        }
        if repositories.contains(&name) {
            return Err(format!("action name '{name}' is the name of a repository"));
        }
        let action = value
            .try_into()
            .map_err(|error| error.to_string())
            .and_then(|fields| Action::new(&name, fields))
            .map_err(|error| format!("{name}: {}", error.trim_end()))?;
        actions.push(action);
    }
    if actions.is_empty() {
        return Err("manifest contains no actions".into());
    }
    Ok(actions)
}

#[cfg(test)]
mod tests;
