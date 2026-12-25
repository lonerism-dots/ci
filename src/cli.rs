use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    Query,
    Run,
}

impl Operation {
    const ALL: [Self; 2] = [Self::Query, Self::Run];

    fn short(self) -> char {
        match self {
            Self::Query => 'Q',
            Self::Run => 'R',
        }
    }

    fn long(self) -> &'static str {
        match self {
            Self::Query => "query",
            Self::Run => "run",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Flag {
    Base,
    Changed,
    Filter,
    Info,
    Json,
    KeepGoing,
    Verbose,
}

/// An option of an operation. Parsing and help both read `OPTIONS`.
struct Opt {
    flag: Flag,
    short: Option<char>,
    long: &'static str,
    value: Option<&'static str>,
    /// Help texts. An operation without a text does not accept the option.
    query: Option<&'static str>,
    run: Option<&'static str>,
}

impl Opt {
    fn help(&self, operation: Operation) -> Option<&'static str> {
        match operation {
            Operation::Query => self.query,
            Operation::Run => self.run,
        }
    }
}

const OPTIONS: &[Opt] = &[
    Opt {
        flag: Flag::Changed,
        short: Some('d'),
        long: "changed",
        value: None,
        query: Some("list only actions affected by changes"),
        run: Some("run only actions affected by changes"),
    },
    Opt {
        flag: Flag::Filter,
        short: Some('f'),
        long: "filter",
        value: Some("text"),
        query: None,
        run: Some("pass a filter to the action"),
    },
    Opt {
        flag: Flag::Info,
        short: Some('i'),
        long: "info",
        value: None,
        query: Some("view action information"),
        run: None,
    },
    Opt {
        flag: Flag::KeepGoing,
        short: Some('k'),
        long: "keep-going",
        value: None,
        query: None,
        run: Some("continue after a failure"),
    },
    Opt {
        flag: Flag::Verbose,
        short: Some('v'),
        long: "verbose",
        value: None,
        query: None,
        run: Some("show commands and stream their output"),
    },
    Opt {
        flag: Flag::Base,
        short: None,
        long: "base",
        value: Some("rev"),
        query: Some("compare changes against a revision"),
        run: Some("compare changes against a revision"),
    },
    Opt {
        flag: Flag::Json,
        short: None,
        long: "json",
        value: None,
        query: Some("print actions as a JSON matrix"),
        run: None,
    },
];

fn options(operation: Operation) -> impl Iterator<Item = &'static Opt> {
    OPTIONS
        .iter()
        .filter(move |option| option.help(operation).is_some())
}

#[derive(Default)]
pub struct Options(BTreeMap<Flag, String>);

impl Options {
    pub fn has(&self, flag: Flag) -> bool {
        self.0.contains_key(&flag)
    }

    pub fn value(&self, flag: Flag) -> Option<&str> {
        self.0.get(&flag).map(String::as_str)
    }
}

pub enum Invocation {
    Help(Option<Operation>),
    Version,
    Execute(Operation, Options, Vec<String>),
}

/// The words of a command line, before they are checked against each other.
#[derive(Default)]
struct Words {
    operations: Vec<Operation>,
    options: Vec<(&'static Opt, String)>,
    targets: Vec<String>,
    help: bool,
    version: bool,
    /// The last option, when its value is missing.
    pending: Option<&'static Opt>,
}

impl Words {
    fn read(arguments: &[String]) -> Result<Self, String> {
        let mut words = Self::default();
        let mut arguments = arguments.iter();
        while let Some(argument) = arguments.next() {
            if let Some(option) = words.pending.take() {
                words.options.push((option, argument.clone()));
            } else if argument == "--" {
                words.targets.extend(arguments.by_ref().cloned());
            } else if let Some(long) = argument.strip_prefix("--") {
                words.read_long(long)?;
            } else if let Some(cluster) = argument.strip_prefix('-') {
                words.read_cluster(cluster)?;
            } else {
                words.targets.push(argument.clone());
            }
        }
        Ok(words)
    }

    fn read_long(&mut self, argument: &str) -> Result<(), String> {
        let (name, value) = match argument.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (argument, None),
        };
        if let Some(option) = OPTIONS.iter().find(|option| option.long == name) {
            return self.push(option, value);
        }
        if value.is_none() {
            if let Some(operation) = Operation::ALL.into_iter().find(|item| item.long() == name) {
                self.operations.push(operation);
                return Ok(());
            }
            match name {
                "help" => {
                    self.help = true;
                    return Ok(());
                }
                "version" => {
                    self.version = true;
                    return Ok(());
                }
                _ => {}
            }
        }
        Err(format!("invalid option '--{argument}'"))
    }

    fn read_cluster(&mut self, cluster: &str) -> Result<(), String> {
        if cluster.is_empty() {
            return Err("invalid option '-'".into());
        }
        for (index, letter) in cluster.char_indices() {
            if let Some(option) = OPTIONS.iter().find(|option| option.short == Some(letter)) {
                let rest = &cluster[index + letter.len_utf8()..];
                if option.value.is_some() && !rest.is_empty() {
                    return self.push(option, Some(rest));
                }
                self.push(option, None)?;
            } else if let Some(operation) = Operation::ALL
                .into_iter()
                .find(|operation| operation.short() == letter)
            {
                self.operations.push(operation);
            } else {
                match letter {
                    'h' => self.help = true,
                    'V' => self.version = true,
                    _ => return Err(format!("invalid option '-{letter}'")),
                }
            }
        }
        Ok(())
    }

    fn push(&mut self, option: &'static Opt, value: Option<&str>) -> Result<(), String> {
        match (option.value, value) {
            (Some(_), Some(value)) => self.options.push((option, value.into())),
            (Some(_), None) => self.pending = Some(option),
            (None, None) => self.options.push((option, String::new())),
            (None, Some(_)) => {
                return Err(format!("option '--{}' does not take a value", option.long));
            }
        }
        Ok(())
    }
}

pub fn parse(arguments: &[String]) -> Result<Invocation, String> {
    let words = Words::read(arguments)?;
    if words.operations.len() > 1 {
        return Err("only one operation may be used at a time".into());
    }
    let operation = words.operations.first().copied();
    if words.help {
        return Ok(Invocation::Help(operation));
    }
    if words.version {
        return Ok(Invocation::Version);
    }
    if let Some(option) = words.pending {
        return Err(format!("option '--{}' requires a value", option.long));
    }
    let operation = operation.ok_or("no operation specified (use -h for help)")?;

    let mut options = Options::default();
    for (option, value) in words.options {
        if option.help(operation).is_none() {
            return Err(format!(
                "option '--{}' is not available with '--{}'",
                option.long,
                operation.long()
            ));
        }
        if option.value.is_some() && value.is_empty() {
            return Err(format!("option '--{}' requires a value", option.long));
        }
        if options.0.insert(option.flag, value).is_some() && option.value.is_some() {
            return Err(format!("option '--{}' is given twice", option.long));
        }
    }
    if options.has(Flag::Base) && !options.has(Flag::Changed) {
        return Err("option '--base' requires '--changed'".into());
    }
    if options.has(Flag::Info) && options.has(Flag::Json) {
        return Err("options '--info' and '--json' may not be used together".into());
    }
    Ok(Invocation::Execute(operation, options, words.targets))
}

pub fn help(operation: Option<Operation>) -> String {
    let Some(operation) = operation else {
        let mut text = String::from(
            "usage:  cargo ci <operation> [...]\n\
             operations:\n    \
             cargo ci {-h --help}\n    \
             cargo ci {-V --version}\n",
        );
        for operation in Operation::ALL {
            text += &format!(
                "    cargo ci {:<13} [options] [target(s)]\n",
                format!("{{-{} --{}}}", operation.short(), operation.long())
            );
        }
        return text + "\nuse 'cargo ci {-h --help}' with an operation for available options\n";
    };

    let rows: Vec<_> = options(operation)
        .map(|option| {
            let short = option
                .short
                .map_or("   ".into(), |short| format!("-{short},"));
            let value = option
                .value
                .map_or(String::new(), |value| format!(" <{value}>"));
            (
                format!("{short} --{}{value}", option.long),
                option.help(operation).unwrap_or_default(),
            )
        })
        .collect();
    let width = rows.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    let mut text = format!(
        "usage:  cargo ci {{-{} --{}}} [options] [target(s)]\noptions:\n",
        operation.short(),
        operation.long()
    );
    for (name, description) in rows {
        text += &format!("  {name:<width$}  {description}\n");
    }
    text
}

#[cfg(test)]
mod tests;
