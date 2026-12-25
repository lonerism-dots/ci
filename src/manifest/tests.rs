use super::{Action, parse};

fn load(text: &str) -> Result<Vec<Action>, String> {
    parse(&format!("version = 2\n{text}"), &["shell".into()])
}

fn error(text: &str) -> String {
    load(text).err().expect("expected an error")
}

#[test]
fn other_versions_are_rejected() {
    let result = parse("version = 1\n[lint]\ncommand = \"true\"\n", &[]);
    assert_eq!(result.err().unwrap(), "unsupported manifest version 1");
    let result = parse("[lint]\ncommand = \"true\"\n", &[]);
    assert_eq!(result.err().unwrap(), "version must be an integer");
}

#[test]
fn actions_keep_the_manifest_order() {
    let actions = load(
        "[verify]\ncommand = \"true\"\n[build]\ncommand = \"true\"\n[lint]\ncommand = \"true\"\n",
    )
    .unwrap();
    let names: Vec<_> = actions.iter().map(|action| action.name.as_str()).collect();
    assert_eq!(names, ["verify", "build", "lint"]);
}

#[test]
fn names_are_letters_digits_dashes_and_underscores() {
    for name in ["rust-test", "qml_tree", "test2"] {
        assert!(load(&format!("[{name}]\ncommand = \"true\"\n")).is_ok());
    }
    for name in ["-test", "", "rust test", "rust/test", "plugin.@release"] {
        let error = error(&format!("[\"{name}\"]\ncommand = \"true\"\n"));
        assert!(error.starts_with(&format!("invalid action name '{name}'")));
    }
}

#[test]
fn repository_names_are_taken() {
    assert_eq!(
        error("[shell]\ncommand = \"true\"\n"),
        "action name 'shell' is the name of a repository"
    );
}

#[test]
fn mistakes_name_the_action() {
    let unknown = error("[lint]\ncommand = \"true\"\nunknown = true\n");
    assert!(unknown.starts_with("lint: unknown field `unknown`"));
    assert!(error("[lint]\nfilter = true\n").starts_with("lint: missing field `command`"));
    assert_eq!(error("[lint]\ncommand = \" \"\n"), "lint: command is empty");
    assert!(error("[rust.lint]\ncommand = \"true\"\n").starts_with("rust: unknown field `lint`"));
    assert_eq!(error(""), "manifest contains no actions");
}

#[test]
fn invalid_paths_are_rejected() {
    for pattern in ["../src/**", "/src/**", "src//file", "!", "src/["] {
        let error = error(&format!(
            "[lint]\ncommand = \"true\"\npaths = [\"{pattern}\"]\n"
        ));
        assert!(error.contains("path pattern"), "{error}");
    }
    for paths in ["[]", "[\"!src/**\"]"] {
        let error = error(&format!("[lint]\ncommand = \"true\"\npaths = {paths}\n"));
        assert_eq!(error, "lint: paths needs at least one pattern without '!'");
    }
}

#[test]
fn the_last_matching_path_decides() {
    let actions = load(
        r#"
[qml-lint]
command = "true"
paths = ["./src/**", "!./src/generated/**", "src/generated/keep.qml"]
"#,
    )
    .unwrap();
    let affected = |path: &str| actions[0].affected(&[path.into()]);
    assert!(affected("src/main.qml"));
    assert!(!affected("src/generated/skip.qml"));
    assert!(affected("src/generated/keep.qml"));
    assert!(!affected("README.md"));
    assert!(affected(".ci/manifest.toml"));
}

#[test]
fn an_action_without_paths_is_always_affected() {
    let actions = load("[lint]\ncommand = \"true\"\n").unwrap();
    assert!(actions[0].affected(&["README.md".into()]));
}
