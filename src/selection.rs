use std::collections::BTreeMap;
use std::slice;

use crate::cli::{Flag, Options};
use crate::manifest::Action;
use crate::repo::{Repository, Workspace};

pub struct Selected<'a> {
    pub repository: &'a Repository,
    pub action: &'a Action,
}

impl Selected<'_> {
    pub fn label(&self) -> String {
        format!("{}/{}", self.repository.name, self.action.name)
    }
}

/// Finds the actions of `targets`, or of every repository without targets.
/// A manual action is included when a target names it, or with `manual`.
pub fn select<'a>(
    workspace: &'a Workspace,
    options: &Options,
    targets: &[String],
    manual: bool,
) -> Result<Vec<Selected<'a>>, String> {
    let mut selected: Vec<Selected<'a>> = Vec::new();
    if targets.is_empty() {
        selected = whole(workspace, &workspace.repositories, manual)?;
    }
    for target in targets {
        for item in resolve(workspace, target, manual)? {
            if !selected
                .iter()
                .any(|other| std::ptr::eq(other.action, item.action))
            {
                selected.push(item);
            }
        }
    }
    if options.has(Flag::Changed) {
        retain_affected(&mut selected, options.value(Flag::Base))?;
    }
    Ok(selected)
}

/// A target is `repository`, `repository/action` or `action`. The last form
/// covers every repository that has the action.
fn resolve<'a>(
    workspace: &'a Workspace,
    target: &str,
    manual: bool,
) -> Result<Vec<Selected<'a>>, String> {
    let (repositories, name) = match target.split_once('/') {
        Some((repository, name)) => {
            let repository = workspace
                .repository(repository)
                .ok_or_else(|| format!("repository '{repository}' was not found"))?;
            (slice::from_ref(repository), name)
        }
        None => match workspace.repository(target) {
            Some(repository) => (slice::from_ref(repository), ""),
            None => (workspace.repositories.as_slice(), target),
        },
    };
    if name.is_empty() {
        return whole(workspace, repositories, manual);
    }
    let found = matching(workspace, repositories, |action| action.name == name)?;
    if found.is_empty() {
        return Err(format!("target '{target}' was not found"));
    }
    Ok(found)
}

fn whole<'a>(
    workspace: &'a Workspace,
    repositories: &'a [Repository],
    manual: bool,
) -> Result<Vec<Selected<'a>>, String> {
    matching(workspace, repositories, |action| manual || !action.manual)
}

fn matching<'a>(
    workspace: &'a Workspace,
    repositories: &'a [Repository],
    predicate: impl Fn(&Action) -> bool,
) -> Result<Vec<Selected<'a>>, String> {
    let mut found = Vec::new();
    for repository in repositories {
        for action in workspace.actions(repository)? {
            if predicate(action) {
                found.push(Selected { repository, action });
            }
        }
    }
    Ok(found)
}

fn retain_affected(selected: &mut Vec<Selected<'_>>, base: Option<&str>) -> Result<(), String> {
    let mut changes = BTreeMap::new();
    for item in selected.iter() {
        let repository = item.repository;
        if !changes.contains_key(&repository.name) {
            changes.insert(repository.name.clone(), repository.changed(base)?);
        }
    }
    selected.retain(|item| item.action.affected(&changes[&item.repository.name]));
    Ok(())
}
