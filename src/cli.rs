#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    Check,
    Test,
    Build,
    Query,
}

impl Operation {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "-C" | "--check" => Some(Self::Check),
            "-T" | "--test" => Some(Self::Test),
            "-B" | "--build" => Some(Self::Build),
            "-Q" | "--query" => Some(Self::Query),
            _ => None,
        }
    }

    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Check => ("C", "check"),
            Self::Test => ("T", "test"),
            Self::Build => ("B", "build"),
            Self::Query => ("Q", "query"),
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            Self::Check => "checks",
            Self::Test => "tests",
            Self::Build => "builds",
            Self::Query => "repositories",
        }
    }

    pub fn runnable() -> [Self; 3] {
        [Self::Check, Self::Test, Self::Build]
    }
}

#[derive(Default)]
pub struct Options {
    pub changed: bool,
    pub base: Option<String>,
    pub verbose: bool,
    pub keep_going: bool,
    pub profile: Option<String>,
    pub filter: Option<String>,
    pub json: bool,
}

pub enum Invocation {
    Help(Option<Operation>),
    Run(Operation, Options, Vec<String>),
}

fn set_once(slot: &mut Option<String>, value: String, name: &str) -> Result<(), String> {
    if slot.replace(value).is_some() {
        return Err(format!("{name} specified more than once"));
    }
    Ok(())
}

pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Invocation, String> {
    let mut args = arguments.into_iter();
    let mut operation = None;
    let mut options = Options::default();
    let mut targets = Vec::new();
    let mut help = false;
    while let Some(argument) = args.next() {
        if argument == "--" {
            targets.extend(args);
            break;
        }
        let mut flags = if let Some(long) = argument.strip_prefix("--") {
            vec![format!("--{long}")].into_iter()
        } else if let Some(short) = argument.strip_prefix('-') {
            if short.is_empty() {
                return Err("invalid option -".into());
            }
            short
                .chars()
                .map(|c| format!("-{c}"))
                .collect::<Vec<_>>()
                .into_iter()
        } else {
            targets.push(argument);
            continue;
        };
        while let Some(flag) = flags.next() {
            if let Some(selected) = Operation::from_name(&flag) {
                if operation.replace(selected).is_some() {
                    return Err("only one operation may be specified".into());
                }
                continue;
            }
            match flag.as_str() {
                "-h" | "--help" => help = true,
                "-d" | "--changed" => options.changed = true,
                "-v" | "--verbose" => options.verbose = true,
                "-k" | "--keep-going" => options.keep_going = true,
                "--json" => options.json = true,
                "-p" | "--profile" | "-f" | "--filter" | "--base" => {
                    let remainder: String =
                        flags.by_ref().map(|part| part[1..].to_string()).collect();
                    let value = if remainder.is_empty() {
                        args.next()
                            .ok_or_else(|| format!("{flag} requires an argument"))?
                    } else {
                        remainder
                    };
                    if value.is_empty() {
                        return Err(format!("{flag} requires a nonempty argument"));
                    }
                    match flag.as_str() {
                        "-p" | "--profile" => set_once(&mut options.profile, value, "--profile")?,
                        "-f" | "--filter" => set_once(&mut options.filter, value, "--filter")?,
                        _ => set_once(&mut options.base, value, "--base")?,
                    }
                }
                _ => return Err(format!("invalid option {flag}")),
            }
        }
    }

    if help {
        return Ok(Invocation::Help(operation));
    }
    let operation = operation.ok_or("no operation specified (use -h for help)")?;
    if options.profile.is_some() && operation != Operation::Build {
        return Err("--profile is only available for builds".into());
    }
    if options.filter.is_some() && operation != Operation::Test {
        return Err("--filter is only available for tests".into());
    }
    if options.json && operation != Operation::Query {
        return Err("--json is only available for queries".into());
    }
    if options.base.is_some() && !options.changed {
        return Err("--base requires --changed".into());
    }
    if operation == Operation::Query && (options.verbose || options.keep_going) {
        return Err("execution options are not available for queries".into());
    }
    Ok(Invocation::Run(operation, options, targets))
}

pub fn help(operation: Option<Operation>) {
    if let Some(operation) = operation {
        let (short, long) = operation.names();
        let target = if operation == Operation::Query {
            "repository(s)"
        } else {
            "target(s)"
        };
        println!("usage:  cargo ci {{-{short} --{long}}} [options] [{target}]");
        println!("options:");
        println!("  -d, --changed        select targets affected by changes");
        println!("      --base <rev>     compare changes against a revision");
        match operation {
            Operation::Query => println!("      --json           print targets as a JSON matrix"),
            _ => {
                match operation {
                    Operation::Build => println!("  -p, --profile <name> select a build profile"),
                    Operation::Test => println!("  -f, --filter <name>  filter tests by name"),
                    _ => {}
                }
                println!("  -k, --keep-going     continue after a failure");
                if operation == Operation::Build {
                    println!("  -v, --verbose        show the build command");
                } else {
                    println!("  -v, --verbose        show command output");
                }
            }
        }
        println!("  -h, --help           show this help");
    } else {
        println!("usage:  cargo ci <operation> [options] [targets]");
        println!("operations:");
        println!("  -C, --check         run checks");
        println!("  -T, --test          run tests");
        println!("  -B, --build         run builds");
        println!("  -Q, --query         query repositories and targets");
        println!("  -h, --help          show this help");
        println!("use 'cargo ci <operation> -h' for operation options");
    }
}

#[cfg(test)]
mod tests;
