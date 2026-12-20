mod cli;
mod config;
mod manifest;
mod output;
mod repo;
mod runner;
mod selection;

use std::process::ExitCode;

use cli::{Invocation, Operation};

fn main() -> ExitCode {
    let invocation = match cli::parse(std::env::args().skip(1)) {
        Ok(invocation) => invocation,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(2);
        }
    };
    match invocation {
        Invocation::Help(operation) => {
            cli::help(operation);
            ExitCode::SUCCESS
        }
        Invocation::Run(operation, options, targets) => {
            let result: Result<bool, String> = (|| {
                let repositories = repo::discover()?;
                if operation == Operation::Query {
                    selection::query(&repositories, &options, &targets)?;
                    return Ok(true);
                }
                let selected = selection::select(&repositories, operation, &options, &targets)?;
                Ok(runner::run(operation, &selected, &options))
            })();
            match result {
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::FAILURE,
                Err(error) => {
                    eprintln!("error: {error}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}
