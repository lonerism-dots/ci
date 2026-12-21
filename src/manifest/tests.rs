use std::fs;

use super::{Manifest, path_rules};

fn load(text: &str) -> Result<Manifest, String> {
    let directory = tempfile::tempdir().unwrap();
    let ci = directory.path().join(".ci");
    fs::create_dir(&ci).unwrap();
    fs::write(ci.join("manifest.toml"), text).unwrap();
    Manifest::load(directory.path())
}

#[test]
fn unsupported_versions_are_rejected() {
    let manifest = load("version = 2\n[checks.bad]\ncommand = \"true\"\n");
    assert!(
        manifest
            .err()
            .unwrap()
            .contains("unsupported manifest version 2")
    );
}

#[test]
fn unknown_fields_are_rejected() {
    let manifest = load("version = 1\n[checks.bad]\ncommand = \"true\"\nunknown = true\n");
    assert!(manifest.err().unwrap().contains("unknown field"));
}

#[test]
fn unknown_workflows_are_rejected() {
    let manifest = load("version = 1\n[checks.bad]\ncommand = \"true\"\nworkflow = \"unknown\"\n");
    assert!(manifest.err().unwrap().contains("unknown variant"));
}

#[test]
fn invalid_globs_are_rejected() {
    let manifest = load("version = 1\n[checks.bad]\ncommand = \"true\"\npaths = [\"[\"]\n");
    assert!(manifest.err().unwrap().contains("invalid path pattern"));
}

#[test]
fn parent_directory_patterns_are_rejected() {
    let result = path_rules(&["../src/**".into()]);
    assert!(
        result
            .err()
            .unwrap()
            .contains("invalid relative path pattern")
    );
}

#[test]
fn relative_patterns_apply_in_declared_order() {
    let manifest = load(
        r#"
version = 1
[checks.qml]
command = "true"
paths = ["./src/**", "!./src/generated/**", "src/generated/keep.qml"]
"#,
    )
    .unwrap();
    let target = &manifest.checks["qml"];
    assert!(target.affected(&["src/main.qml".into()]).unwrap());
    assert!(!target.affected(&["src/generated/skip.qml".into()]).unwrap());
    assert!(target.affected(&["src/generated/keep.qml".into()]).unwrap());
}
