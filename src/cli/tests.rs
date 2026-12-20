use super::{Invocation, Operation, parse};

#[test]
fn missing_operation_is_an_error() {
    let result = parse(Vec::<String>::new());
    assert_eq!(
        result.err().as_deref(),
        Some("no operation specified (use -h for help)")
    );
}

#[test]
fn help_selects_the_operation() {
    assert!(matches!(
        parse(["-Bh"].map(str::to_string)).unwrap(),
        Invocation::Help(Some(Operation::Build))
    ));
    assert!(matches!(
        parse(["-h"].map(str::to_string)).unwrap(),
        Invocation::Help(None)
    ));
}

#[test]
fn grouped_options_select_the_build_profile() {
    let invocation = parse(["-Bvp", "release", "shell/plugin"].map(str::to_string)).unwrap();
    let Invocation::Run(Operation::Build, options, targets) = invocation else {
        panic!("expected a build invocation");
    };
    assert!(options.verbose);
    assert_eq!(options.profile.as_deref(), Some("release"));
    assert_eq!(targets, ["shell/plugin"]);
}

#[test]
fn grouped_options_preserve_the_test_filter() {
    let invocation =
        parse(["-Tvf", "config with spaces", "shell/rust"].map(str::to_string)).unwrap();
    let Invocation::Run(Operation::Test, options, targets) = invocation else {
        panic!("expected a test invocation");
    };
    assert!(options.verbose);
    assert_eq!(options.filter.as_deref(), Some("config with spaces"));
    assert_eq!(targets, ["shell/rust"]);
}

#[test]
fn base_requires_changed_mode() {
    let result = parse(["-C", "--base", "HEAD^1", "shell/"].map(str::to_string));
    assert_eq!(result.err().as_deref(), Some("--base requires --changed"));

    let invocation = parse(["-Cd", "--base", "HEAD^1", "shell/"].map(str::to_string)).unwrap();
    let Invocation::Run(Operation::Check, options, targets) = invocation else {
        panic!("expected a check invocation");
    };
    assert!(options.changed);
    assert_eq!(options.base.as_deref(), Some("HEAD^1"));
    assert_eq!(targets, ["shell/"]);
}
