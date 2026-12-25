use serde::Serialize;

use crate::cli::{Flag, Options};
use crate::manifest::Action;
use crate::selection::Selected;

pub fn print(selected: &[Selected<'_>], options: &Options) -> Result<(), String> {
    if options.has(Flag::Json) {
        return print_matrix(selected);
    }
    for item in selected {
        if options.has(Flag::Info) {
            print_information(&item.repository.name, item.action);
        } else if item.action.manual {
            println!("{} [manual]", item.label());
        } else {
            println!("{}", item.label());
        }
    }
    Ok(())
}

fn print_information(repository: &str, action: &Action) {
    let paths = action.paths.as_ref().map(|rules| {
        let patterns: Vec<_> = rules.iter().map(|rule| rule.pattern.as_str()).collect();
        patterns.join("  ")
    });
    let flag = |value| if value { "Yes" } else { "No" };
    print_field("Repository", repository);
    print_field("Name", &action.name);
    print_field(
        "Description",
        action.description.as_deref().unwrap_or("None"),
    );
    print_field("Command", action.command.trim());
    print_field("Paths", paths.as_deref().unwrap_or("None"));
    print_field("Filter", flag(action.filter));
    print_field("Stream", flag(action.stream));
    print_field("Manual", flag(action.manual));
    println!();
}

fn print_field(name: &str, value: &str) {
    let value = value.replace('\n', &format!("\n{:18}", ""));
    println!("{name:<16}: {value}");
}

/// The matrix GitHub Actions builds jobs from.
#[derive(Serialize)]
struct Matrix<'a> {
    include: Vec<Job<'a>>,
}

#[derive(Serialize)]
struct Job<'a> {
    action: &'a str,
    target: String,
    manual: bool,
}

fn print_matrix(selected: &[Selected<'_>]) -> Result<(), String> {
    let include = selected
        .iter()
        .map(|item| Job {
            action: &item.action.name,
            target: item.label(),
            manual: item.action.manual,
        })
        .collect();
    let matrix = serde_json::to_string(&Matrix { include }).map_err(|error| error.to_string())?;
    println!("{matrix}");
    Ok(())
}
