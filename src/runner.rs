use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::cli::{Operation, Options};
use crate::output::{self, Outcome, Status};
use crate::selection::Selected;

struct Run {
    success: bool,
    log: Vec<u8>,
}

fn execute(target: &Selected<'_>, options: &Options) -> Result<Run, String> {
    let mut command = Command::new("bash");
    command
        .current_dir(&target.repository.root)
        .args(["-euo", "pipefail", "-c", &target.command, "ci"])
        .args(options.filter.as_deref())
        .stdin(Stdio::null());

    if options.verbose {
        println!("{}", target.command);
        let status = command
            .status()
            .map_err(|error| format!("cannot execute {}: {error}", target.qualified()))?;
        return Ok(Run {
            success: status.success(),
            log: Vec::new(),
        });
    }

    let (mut reader, writer) = io::pipe().map_err(|error| error.to_string())?;
    command
        .stdout(writer.try_clone().map_err(|error| error.to_string())?)
        .stderr(writer);
    let mut child = command
        .spawn()
        .map_err(|error| format!("cannot execute {}: {error}", target.qualified()))?;
    // The parent must release both writes before reading to EOF.
    drop(command);
    let mut log = Vec::new();
    let read = reader.read_to_end(&mut log);
    let status = child.wait().map_err(|error| error.to_string())?;
    read.map_err(|error| error.to_string())?;
    Ok(Run {
        success: status.success(),
        log,
    })
}

pub fn run(operation: Operation, targets: &[Selected<'_>], options: &Options) -> bool {
    if targets.is_empty() {
        println!("no {} to run", operation.plural());
        return true;
    }

    let start = Instant::now();
    let width = targets
        .iter()
        .map(|target| target.qualified().chars().count())
        .max()
        .unwrap_or(0);
    let mut outcomes = Vec::with_capacity(targets.len());
    let category = if targets.len() == 1 {
        operation.names().1
    } else {
        operation.plural()
    };
    println!(":: Running {} {category}...", targets.len());
    for (index, target) in targets.iter().enumerate() {
        let name = target.qualified();
        if outcomes
            .last()
            .is_some_and(|result: &Outcome| result.status != Status::Passed)
            && !options.keep_going
        {
            outcomes.push(Outcome {
                name,
                status: Status::NotRun,
                elapsed: Duration::ZERO,
            });
            continue;
        }
        print!("({}/{}) {name:<width$}  ", index + 1, targets.len());
        if options.verbose {
            println!();
        }
        if let Err(error) = io::stdout().flush() {
            eprintln!("error: cannot write progress: {error}");
            return false;
        }
        let started = Instant::now();
        let result = execute(target, options);
        let status = if result.as_ref().is_ok_and(|run| run.success) {
            Status::Passed
        } else {
            Status::Failed
        };
        println!("{}", status.label());
        if let Err(error) = io::stdout().flush() {
            eprintln!("error: cannot write result: {error}");
            return false;
        }
        match result {
            Ok(run) if !run.success && !run.log.is_empty() => {
                if let Err(error) = io::stderr().write_all(&run.log) {
                    eprintln!("error: cannot write log: {error}");
                    return false;
                }
                if !run.log.ends_with(b"\n") {
                    eprintln!();
                }
            }
            Err(error) => eprintln!("error: {error}"),
            _ => {}
        }
        outcomes.push(Outcome {
            name,
            status,
            elapsed: started.elapsed(),
        });
    }

    output::summary(&outcomes, start.elapsed());
    outcomes
        .iter()
        .all(|result| result.status == Status::Passed)
}
