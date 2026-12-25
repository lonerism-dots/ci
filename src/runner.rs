use std::fs::File;
use std::io::{self, Write};
use std::os::unix::fs::FileExt;
use std::process::Stdio;

use crate::cli::{Flag, Options};
use crate::output;
use crate::selection::Selected;

/// Runs the actions in order and returns whether all of them succeeded.
pub fn run(selected: &[Selected<'_>], options: &Options) -> Result<bool, String> {
    if options.has(Flag::Filter)
        && let Some(item) = selected.iter().find(|item| !item.action.filter)
    {
        return Err(format!("{} does not accept a filter", item.label()));
    }
    let total = selected.len();
    if total == 0 {
        println!(" there is nothing to do");
        return Ok(true);
    }

    let noun = if total == 1 { "action" } else { "actions" };
    println!(":: Running {total} {noun}...");
    let width = total.to_string().len();
    let mut failed = Vec::new();
    for (index, item) in selected.iter().enumerate() {
        println!("({:>width$}/{total}) {}", index + 1, item.label());
        if execute(item, options)? {
            continue;
        }
        output::error(format_args!("{} failed", item.label()));
        failed.push(item.label());
        if !options.has(Flag::KeepGoing) {
            break;
        }
    }
    if failed.len() > 1 {
        output::error(format_args!(
            "{} actions failed: {}",
            failed.len(),
            failed.join(", ")
        ));
    }
    Ok(failed.is_empty())
}

/// Runs one action. Its output is shown as it comes for a streaming action
/// and with `--verbose`, otherwise only after a failure.
fn execute(item: &Selected<'_>, options: &Options) -> Result<bool, String> {
    let failure = |error: io::Error| format!("cannot run {}: {error}", item.label());
    let action = item.action;
    let mut command = item.repository.command("bash");
    command
        .args(["-euo", "pipefail", "-c", &action.command, "ci"])
        .args(options.value(Flag::Filter))
        .stdin(Stdio::null());

    if options.has(Flag::Verbose) {
        println!("{}", action.command.trim());
    }
    if action.stream || options.has(Flag::Verbose) {
        return Ok(command.status().map_err(failure)?.success());
    }

    let log = tempfile::tempfile().map_err(failure)?;
    command
        .stdout(log.try_clone().map_err(failure)?)
        .stderr(log.try_clone().map_err(failure)?);
    let success = command.status().map_err(failure)?.success();
    if !success {
        print_log(&log).map_err(failure)?;
    }
    Ok(success)
}

fn print_log(log: &File) -> io::Result<()> {
    // Processes the action left behind share the file's position and may
    // still write, so the log is read by offset and up to its current end.
    let mut content = vec![0; log.metadata()?.len() as usize];
    log.read_exact_at(&mut content, 0)?;
    if content.last().is_some_and(|byte| *byte != b'\n') {
        content.push(b'\n');
    }
    io::stderr().write_all(&content)
}
