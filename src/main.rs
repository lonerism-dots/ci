mod cli;
mod config;
mod manifest;
mod output;
mod query;
mod repo;
mod runner;
mod selection;

use std::process::ExitCode;

use cli::{Invocation, Operation};
use repo::Workspace;

/// Returns whether every action the command ran succeeded.
fn execute(invocation: Invocation) -> Result<bool, String> {
    match invocation {
        Invocation::Help(operation) => print!("{}", cli::help(operation)),
        Invocation::Version => println!("Lonerism CI v{}", env!("CARGO_PKG_VERSION")),
        Invocation::Execute(operation, options, targets) => {
            let workspace = Workspace::discover()?;
            let listing = operation == Operation::Query;
            let selected = selection::select(&workspace, &options, &targets, listing)?;
            match operation {
                Operation::Query => query::print(&selected, &options)?,
                Operation::Run => return runner::run(&selected, &options),
            }
        }
    }
    Ok(true)
}

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    match cli::parse(&arguments).and_then(execute) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            output::error(error);
            ExitCode::FAILURE
        }
    }
}
