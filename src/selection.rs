use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::cli::{Operation, Options};
use crate::manifest::{Manifest, Target, Workflow};
use crate::repo::Repository;

pub struct Selected<'a> {
    pub repository: &'a Repository,
    pub operation: Operation,
    pub name: String,
    pub command: String,
    pub description: Option<String>,
    pub workflow: Workflow,
    pub profiles: Vec<String>,
    pub filter: bool,
}

impl Selected<'_> {
    pub fn qualified(&self) -> String {
        format!("{}/{}", self.repository.name, self.name)
    }
}

fn repository_named<'a>(
    repositories: &'a [Repository],
    name: &str,
) -> Result<&'a Repository, String> {
    repositories
        .iter()
        .find(|repo| repo.name == name)
        .ok_or_else(|| format!("repository {name:?} is not available"))
}

fn selected<'a>(
    repo: &'a Repository,
    operation: Operation,
    name: &str,
    target: &Target,
    options: &Options,
) -> Result<Selected<'a>, String> {
    let command = match &options.profile {
        Some(profile) => target
            .profiles
            .get(profile)
            .ok_or_else(|| format!("{}/{} has no profile {profile:?}", repo.name, name))?
            .command
            .clone(),
        None => target.command.clone(),
    };
    if options.filter.is_some() && !target.filter {
        return Err(format!(
            "{}/{} does not support test filtering",
            repo.name, name
        ));
    }
    Ok(Selected {
        repository: repo,
        operation,
        name: name.into(),
        command,
        description: target.description.clone(),
        workflow: target.workflow(operation),
        profiles: target.profiles.keys().cloned().collect(),
        filter: target.filter,
    })
}

pub fn select<'a>(
    repositories: &'a [Repository],
    operation: Operation,
    options: &Options,
    targets: &[String],
) -> Result<Vec<Selected<'a>>, String> {
    let mut requested = Vec::new();
    if targets.is_empty() {
        requested.extend(repositories.iter().map(|repo| (repo, None)));
    } else {
        for target in targets {
            let (repo, name) = match target.split_once('/') {
                Some((repo, "")) => (repo, None),
                Some((repo, name)) => (repo, Some(name)),
                None => ("ci", Some(target.as_str())),
            };
            requested.push((repository_named(repositories, repo)?, name));
        }
    }

    let mut manifests = BTreeMap::new();
    let mut changes = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();

    for (repo, name) in requested {
        if !manifests.contains_key(&repo.name) {
            manifests.insert(repo.name.clone(), Manifest::load(&repo.root)?);
            if options.changed {
                changes.insert(repo.name.clone(), repo.changed(options.base.as_deref())?);
            }
        }
        let manifest = &manifests[&repo.name];
        let available = manifest.targets(operation);
        let candidates: Vec<(&str, &Target)> = match name {
            Some(name) => vec![(
                name,
                available.get(name).ok_or_else(|| {
                    format!(
                        "unknown {} target {}/{}",
                        operation.names().1,
                        repo.name,
                        name
                    )
                })?,
            )],
            None => available
                .iter()
                .map(|(name, target)| (name.as_str(), target))
                .collect(),
        };
        for (name, target) in candidates {
            if !seen.insert((repo.name.clone(), name.to_string())) {
                continue;
            }
            if let Some(changed) = changes.get(&repo.name)
                && !target.affected(changed)?
            {
                continue;
            }
            result.push(selected(repo, operation, name, target, options)?);
        }
    }
    Ok(result)
}

#[derive(Serialize)]
struct MatrixEntry {
    operation: String,
    target: String,
    name: String,
    workflow: Workflow,
}

#[derive(Serialize)]
struct Matrix {
    include: Vec<MatrixEntry>,
}

pub fn query(
    repositories: &[Repository],
    options: &Options,
    targets: &[String],
) -> Result<(), String> {
    if targets.is_empty() && !options.json && !options.changed {
        for repo in repositories {
            println!("{}", repo.name);
        }
        return Ok(());
    }

    let targets: Vec<_> = if targets.is_empty() {
        repositories
            .iter()
            .map(|repo| format!("{}/", repo.name))
            .collect()
    } else {
        targets
            .iter()
            .map(|name| format!("{}/", name.trim_end_matches('/')))
            .collect()
    };
    let mut matrix = Matrix {
        include: Vec::new(),
    };
    for operation in Operation::runnable() {
        let selected = select(repositories, operation, options, &targets)?;
        if !options.json && !selected.is_empty() {
            println!("{}:", operation.plural());
        }
        for item in selected {
            if options.json {
                matrix.include.push(MatrixEntry {
                    operation: format!("--{}", item.operation.names().1),
                    target: item.qualified(),
                    name: item
                        .description
                        .filter(|description| !description.trim().is_empty())
                        .unwrap_or(item.name),
                    workflow: item.workflow,
                });
            } else {
                print!("  {}", item.qualified());
                if let Some(description) = item.description {
                    print!("  {description}");
                }
                if !item.profiles.is_empty() {
                    print!(" (profiles: {})", item.profiles.join(", "));
                }
                if item.filter {
                    print!(" (filter)");
                }
                println!();
            }
        }
    }
    if options.json {
        println!(
            "{}",
            serde_json::to_string(&matrix).map_err(|error| error.to_string())?
        );
    }
    Ok(())
}
