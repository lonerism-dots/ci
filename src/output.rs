use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Passed,
    Failed,
    NotRun,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::NotRun => "not run",
        }
    }
}

pub struct Outcome {
    pub name: String,
    pub status: Status,
    pub elapsed: Duration,
}

pub fn summary(outcomes: &[Outcome], elapsed: Duration) {
    let width = outcomes
        .iter()
        .map(|item| item.name.chars().count())
        .max()
        .unwrap_or(0)
        .max("Target".len());
    println!();
    println!("{:<width$}  {:<7}  Time", "Target", "Result");
    for item in outcomes {
        let time = if item.status == Status::NotRun {
            "-".to_string()
        } else {
            format!("{:.1}s", item.elapsed.as_secs_f64())
        };
        println!(
            "{:<width$}  {:<7}  {}",
            item.name,
            item.status.label(),
            time
        );
    }
    let passed = outcomes
        .iter()
        .filter(|item| item.status == Status::Passed)
        .count();
    let failed = outcomes
        .iter()
        .filter(|item| item.status == Status::Failed)
        .count();
    let not_run = outcomes.len() - passed - failed;
    print!("\n{passed} passed, {failed} failed");
    if not_run != 0 {
        print!(", {not_run} not run");
    }
    println!(" ({:.1}s)", elapsed.as_secs_f64());
}
