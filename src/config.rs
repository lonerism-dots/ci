use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path};

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub repositories: Vec<String>,
}

impl Config {
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = root.join("config.toml");
        let text = fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let config: Self =
            toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        let mut names = BTreeSet::new();
        for name in &config.repositories {
            let mut parts = Path::new(name).components();
            if !matches!(parts.next(), Some(Component::Normal(part)) if part == name.as_str())
                || parts.next().is_some()
                || !names.insert(name)
            {
                return Err(format!(
                    "{}: invalid or duplicate repository name {name:?}",
                    path.display()
                ));
            }
        }
        if names.is_empty() {
            return Err(format!("{}: no repositories configured", path.display()));
        }
        Ok(config)
    }
}
