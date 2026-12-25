use super::{Flag, Invocation, Operation, Options, help, parse};

fn read(arguments: &[&str]) -> Result<Invocation, String> {
    let arguments: Vec<_> = arguments.iter().map(|word| word.to_string()).collect();
    parse(&arguments)
}

fn error(arguments: &[&str]) -> String {
    read(arguments).err().expect("expected an error")
}

fn execute(arguments: &[&str]) -> (Operation, Options, Vec<String>) {
    match read(arguments) {
        Ok(Invocation::Execute(operation, options, targets)) => (operation, options, targets),
        Ok(_) => panic!("expected an operation to execute"),
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn exactly_one_operation_is_required() {
    assert_eq!(error(&[]), "no operation specified (use -h for help)");
    for arguments in [["-QR", "shell"], ["-R", "--query"]] {
        assert_eq!(
            error(&arguments),
            "only one operation may be used at a time"
        );
    }
}

#[test]
fn help_selects_the_operation() {
    assert!(matches!(
        read(&["-Rh"]),
        Ok(Invocation::Help(Some(Operation::Run)))
    ));
    assert!(matches!(read(&["-h"]), Ok(Invocation::Help(None))));
}

#[test]
fn help_lists_only_the_options_of_the_operation() {
    let run = help(Some(Operation::Run));
    assert!(run.contains("  -f, --filter <text>  pass a filter to the action\n"));
    assert!(!run.contains("--info"));
    let query = help(Some(Operation::Query));
    assert!(query.contains("  -i, --info        view action information\n"));
    assert!(!query.contains("--filter"));
}

#[test]
fn options_can_be_grouped_in_any_order() {
    for arguments in [["-Rdk", "shell"], ["-dkR", "shell"], ["shell", "-kRd"]] {
        let (operation, options, targets) = execute(&arguments);
        assert_eq!(operation, Operation::Run);
        assert!(options.has(Flag::Changed));
        assert!(options.has(Flag::KeepGoing));
        assert!(!options.has(Flag::Verbose));
        assert_eq!(targets, ["shell"]);
    }
}

#[test]
fn values_follow_an_option_in_every_form() {
    for arguments in [
        &["-Rf", "a b"][..],
        &["-Rfa b"],
        &["-R", "--filter", "a b"],
        &["-R", "--filter=a b"],
    ] {
        let (_, options, targets) = execute(arguments);
        assert_eq!(options.value(Flag::Filter), Some("a b"));
        assert!(targets.is_empty());
    }
    let (_, options, _) = execute(&["-Rf", "--exact"]);
    assert_eq!(options.value(Flag::Filter), Some("--exact"));
}

#[test]
fn invalid_options_are_named() {
    assert_eq!(error(&["-Z"]), "invalid option '-Z'");
    assert_eq!(error(&["--nope"]), "invalid option '--nope'");
    assert_eq!(error(&["-"]), "invalid option '-'");
    assert_eq!(error(&["-Rf"]), "option '--filter' requires a value");
    assert_eq!(
        error(&["-R", "--filter="]),
        "option '--filter' requires a value"
    );
    assert_eq!(
        error(&["-R", "--changed=x"]),
        "option '--changed' does not take a value"
    );
    assert_eq!(error(&["-Rfa", "-fb"]), "option '--filter' is given twice");
}

#[test]
fn options_are_checked_against_the_operation_and_each_other() {
    assert_eq!(
        error(&["-Ri"]),
        "option '--info' is not available with '--run'"
    );
    assert_eq!(
        error(&["-Qk"]),
        "option '--keep-going' is not available with '--query'"
    );
    assert_eq!(
        error(&["-R", "--base", "HEAD^1"]),
        "option '--base' requires '--changed'"
    );
    assert_eq!(
        error(&["-Qi", "--json"]),
        "options '--info' and '--json' may not be used together"
    );
}

#[test]
fn words_after_a_separator_are_targets() {
    let (_, _, targets) = execute(&["-R", "--", "-d", "shell"]);
    assert_eq!(targets, ["-d", "shell"]);
}
