use std::fs::File;
use std::io::{self, Write};
use std::os::unix::fs::FileExt;
use std::process::Stdio;
use std::time::{Duration, Instant};

use crate::cli::{Operation, Options};
use crate::output::{self, Outcome, Status};
use crate::selection::Selected;

struct Run {
    success: bool,
    log: Option<CapturedLog>,
}

struct CapturedLog {
    file: File,
    length: u64,
}

impl CapturedLog {
    fn print(&self) -> io::Result<()> {
        let mut buffer = [0; 8192];
        let mut offset = 0;
        let mut last = None;
        let mut stderr = io::stderr().lock();
        while offset < self.length {
            let remaining = (self.length - offset).min(buffer.len() as u64) as usize;
            let count = self.file.read_at(&mut buffer[..remaining], offset)?;
            if count == 0 {
                break;
            }
            stderr.write_all(&buffer[..count])?;
            offset += count as u64;
            last = Some(buffer[count - 1]);
        }
        if last.is_some_and(|byte| byte != b'\n') {
            stderr.write_all(b"\n")?;
        }
        stderr.flush()
    }
}

fn execute(target: &Selected<'_>, options: &Options) -> Result<Run, String> {
    let mut command = target.repository.command("bash");
    command
        .args(["-euo", "pipefail", "-c", &target.command, "ci"])
        .args(options.filter.as_deref())
        .stdin(Stdio::null());

    if options.verbose {
        println!("{}", target.command);
        io::stdout()
            .flush()
            .map_err(|error| format!("cannot write command: {error}"))?;
    }
    if target.operation == Operation::Build || options.verbose {
        let status = command
            .status()
            .map_err(|error| format!("cannot execute {}: {error}", target.qualified()))?;
        return Ok(Run {
            success: status.success(),
            log: None,
        });
    }

    let file =
        tempfile::tempfile().map_err(|error| format!("cannot create command log: {error}"))?;
    command
        .stdout(file.try_clone().map_err(|error| error.to_string())?)
        .stderr(file.try_clone().map_err(|error| error.to_string())?);
    let status = command
        .status()
        .map_err(|error| format!("cannot execute {}: {error}", target.qualified()))?;
    drop(command);
    let success = status.success();
    // Background children may keep writing after the target has exited.
    let log = if success {
        None
    } else {
        let length = file.metadata().map_err(|error| error.to_string())?.len();
        Some(CapturedLog { file, length })
    };
    Ok(Run { success, log })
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
    let building = operation == Operation::Build;
    if building {
        let category = if targets.len() == 1 {
            "target"
        } else {
            "targets"
        };
        println!(":: Building {} {category}...", targets.len());
    } else {
        let category = if targets.len() == 1 {
            operation.names().1
        } else {
            operation.plural()
        };
        println!(":: Running {} {category}...", targets.len());
    }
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
        if building {
            println!("({}/{}) {name}", index + 1, targets.len());
        } else {
            print!("({}/{}) {name:<width$}  ", index + 1, targets.len());
            if options.verbose {
                println!();
            }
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
        if !building {
            println!("{}", status.label());
            if let Err(error) = io::stdout().flush() {
                eprintln!("error: cannot write result: {error}");
                return false;
            }
        }
        match result {
            Ok(run) => {
                if let Some(log) = run.log
                    && let Err(error) = log.print()
                {
                    eprintln!("error: cannot write log: {error}");
                    return false;
                }
            }
            Err(error) => eprintln!("error: {error}"),
        }
        outcomes.push(Outcome {
            name,
            status,
            elapsed: started.elapsed(),
        });
    }

    if !building {
        output::summary(&outcomes, start.elapsed());
    }
    outcomes
        .iter()
        .all(|result| result.status == Status::Passed)
}
