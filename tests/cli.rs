use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_WORKSPACE: AtomicU64 = AtomicU64::new(0);

struct Workspace {
    root: PathBuf,
}

impl Workspace {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "lonerism-ci-test-{}-{}",
            std::process::id(),
            NEXT_WORKSPACE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).expect("create test workspace");
        let fixture = Self { root };
        fixture.repository("ci", "version = 2\n[ci-lint]\ncommand = \"true\"\n");
        fixture.write(
            "ci/config.toml",
            "repositories = [\"ci\", \"shell\", \"dotfiles\", \"missing\"]\n",
        );
        fixture
    }

    fn repository(&self, name: &str, manifest: &str) {
        fs::create_dir_all(self.root.join(name).join(".ci")).expect("create fixture repo");
        git(&self.root.join(name), &["init", "-q"]);
        self.write(&format!("{name}/.ci/manifest.toml"), manifest);
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).expect("create fixture directory");
        fs::write(path, content).expect("write fixture");
    }

    fn commit(&self, name: &str) {
        let path = self.root.join(name);
        git(&path, &["add", "."]);
        git(
            &path,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "test fixture",
            ],
        );
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lonerism-ci"));
        clean_git(&mut command);
        command
            .current_dir(self.root.join("ci"))
            .args(args)
            .output()
            .expect("run CI")
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn clean_git(command: &mut Command) {
    command
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
}

fn git(path: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    clean_git(&mut command);
    let output = command
        .current_dir(path)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn every_error_exits_with_one() {
    let workspace = Workspace::new();
    for (arguments, message) in [
        (&[][..], "no operation specified (use -h for help)"),
        (&["-R", "nope"], "target 'nope' was not found"),
        (&["-R", "ci/nope"], "target 'ci/nope' was not found"),
        (&["-R", "nope/lint"], "repository 'nope' was not found"),
    ] {
        let result = workspace.run(arguments);
        assert_eq!(result.status.code(), Some(1));
        assert_eq!(stderr(&result), format!("error: {message}\n"));
        assert!(stdout(&result).is_empty());
    }
}

#[test]
fn discovery_requires_a_git_root_and_manifest_in_an_allowed_directory() {
    let workspace = Workspace::new();
    workspace.repository("shell", "version = 2\n[lint]\ncommand = \"true\"\n");
    workspace.repository("unlisted", "version = 2");
    workspace.write("dotfiles/.ci/manifest.toml", "version = 2");
    workspace.repository("missing", "version = 2");
    fs::remove_file(workspace.root.join("missing/.ci/manifest.toml")).unwrap();

    let result = workspace.run(&["-Q"]);
    assert!(result.status.success());
    assert_eq!(stdout(&result), "ci/ci-lint\nshell/lint\n");
    assert!(!workspace.run(&["-R", "unlisted/"]).status.success());
    assert!(!workspace.run(&["-R", "dotfiles/"]).status.success());
}

#[test]
fn discovery_accepts_linked_worktrees() {
    let workspace = Workspace::new();
    workspace.repository("shell", "version = 2\n[lint]\ncommand = \"true\"\n");
    workspace.commit("shell");
    git(
        &workspace.root.join("shell"),
        &["worktree", "add", "--detach", "../dotfiles"],
    );
    let query = workspace.run(&["-Q"]);
    assert!(query.status.success(), "{}", stderr(&query));
    assert_eq!(stdout(&query), "ci/ci-lint\nshell/lint\ndotfiles/lint\n");
}

#[test]
fn targets_name_a_repository_an_action_or_both() {
    let workspace = Workspace::new();
    let manifest = r#"
version = 2
[rust-lint]
command = "true"
[rust-test]
command = "true"
[demo]
command = "true"
manual = true
"#;
    workspace.repository("shell", manifest);
    workspace.repository("dotfiles", manifest);
    let run = |targets: &[&str]| {
        let result = workspace.run(&[&["-R"], targets].concat());
        assert!(result.status.success(), "{}", stderr(&result));
        stdout(&result)
    };

    let whole = ":: Running 2 actions...\n(1/2) shell/rust-lint\n(2/2) shell/rust-test\n";
    assert_eq!(run(&["shell"]), whole);
    assert_eq!(run(&["shell/"]), whole);
    assert_eq!(run(&["shell", "shell/rust-test"]), whole);
    assert_eq!(
        run(&["shell/rust-test"]),
        ":: Running 1 action...\n(1/1) shell/rust-test\n"
    );
    assert_eq!(
        run(&["rust-test"]),
        ":: Running 2 actions...\n(1/2) shell/rust-test\n(2/2) dotfiles/rust-test\n"
    );
    assert_eq!(
        run(&["shell/demo"]),
        ":: Running 1 action...\n(1/1) shell/demo\n"
    );
    assert!(!run(&[]).contains("demo"));
}

#[test]
fn queries_list_actions_and_their_information() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 2
[rust-test]
description = "Run Rust tests"
command = """
echo first
echo second
"""
paths = ["src/**", "!src/generated/**"]
filter = true
[demo]
command = "true"
manual = true
"#,
    );
    let result = workspace.run(&["-Q", "shell"]);
    assert_eq!(stdout(&result), "shell/rust-test\nshell/demo [manual]\n");

    let result = workspace.run(&["-Qi", "shell/rust-test"]);
    assert_eq!(
        stdout(&result),
        "Repository      : shell
Name            : rust-test
Description     : Run Rust tests
Command         : echo first
                  echo second
Paths           : src/**  !src/generated/**
Filter          : Yes
Stream          : No
Manual          : No

"
    );

    let result = workspace.run(&["-Q", "--json", "shell"]);
    let matrix: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        matrix,
        serde_json::json!({"include": [
            {"action": "rust-test", "target": "shell/rust-test", "manual": false},
            {"action": "demo", "target": "shell/demo", "manual": true}
        ]})
    );
}

#[test]
fn changed_mode_sees_uncommitted_untracked_and_deleted_files() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 2
[qml-lint]
command = "true"
paths = ["src/**/*.qml", "!src/generated/**"]
[rust-lint]
command = "true"
paths = ["**/*.rs"]
"#,
    );
    let changed = |arguments: &[&str]| {
        let result = workspace.run(&[&["-Qd", "shell"], arguments].concat());
        assert!(result.status.success(), "{}", stderr(&result));
        stdout(&result)
    };
    workspace.write("shell/src/main.qml", "content");
    workspace.write("shell/src/generated/skip.qml", "content");
    workspace.commit("shell");
    workspace.write("shell/src/generated/skip.qml", "edited");
    assert_eq!(changed(&[]), "");
    assert_eq!(
        stdout(&workspace.run(&["-Rd", "shell"])),
        " there is nothing to do\n"
    );

    workspace.write("shell/src/new.qml", "untracked");
    assert_eq!(changed(&[]), "shell/qml-lint\n");
    fs::remove_file(workspace.root.join("shell/src/new.qml")).unwrap();
    fs::remove_file(workspace.root.join("shell/src/main.qml")).unwrap();
    assert_eq!(changed(&[]), "shell/qml-lint\n");

    workspace.commit("shell");
    assert_eq!(changed(&[]), "");
    assert_eq!(changed(&["--base", "HEAD^1"]), "shell/qml-lint\n");
    let result = workspace.run(&["-Rd", "--base", "missing-ref", "shell"]);
    assert_eq!(result.status.code(), Some(1));
}

#[test]
fn changed_mode_includes_new_repositories_without_commits() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        "version = 2\n[lint]\ncommand = \"true\"\npaths = [\"**/*.rs\"]\n",
    );
    let result = workspace.run(&["-Qd", "shell"]);
    assert!(result.status.success(), "{}", stderr(&result));
    assert_eq!(stdout(&result), "shell/lint\n");
}

#[test]
fn filters_reach_only_the_actions_that_accept_them() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 2
[rust-test]
command = 'printf "filter=%s\n" "$@"'
filter = true
[qml-test]
command = "touch ran"
"#,
    );
    let result = workspace.run(&["-Rvf", "config with spaces", "shell/rust-test"]);
    assert!(result.status.success(), "{}", stderr(&result));
    assert!(stdout(&result).ends_with("filter=config with spaces\n"));

    let result = workspace.run(&["-Rf", "config", "shell"]);
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(
        stderr(&result),
        "error: shell/qml-test does not accept a filter\n"
    );
    assert!(!workspace.root.join("shell/ran").exists());
}

#[test]
fn output_is_streamed_or_kept_for_a_failure() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 2
[build]
command = "echo built; echo warning >&2"
stream = true
[lint]
command = "echo clean"
"#,
    );
    let result = workspace.run(&["-R", "shell"]);
    assert!(result.status.success());
    assert_eq!(
        stdout(&result),
        ":: Running 2 actions...\n(1/2) shell/build\nbuilt\n(2/2) shell/lint\n"
    );
    assert_eq!(stderr(&result), "warning\n");

    let result = workspace.run(&["-Rv", "shell/lint"]);
    assert_eq!(
        stdout(&result),
        ":: Running 1 action...\n(1/1) shell/lint\necho clean\nclean\n"
    );
}

#[test]
fn a_failure_stops_the_run_unless_keep_going_is_requested() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 2
[first]
command = """
echo output
echo diagnostics >&2
false
echo hidden
"""
[second]
command = "exit 3"
stream = true
[third]
command = "true"
"#,
    );
    let stopped = workspace.run(&["-R", "shell"]);
    assert_eq!(stopped.status.code(), Some(1));
    assert_eq!(
        stdout(&stopped),
        ":: Running 3 actions...\n(1/3) shell/first\n"
    );
    assert_eq!(
        stderr(&stopped),
        "output\ndiagnostics\nerror: shell/first failed\n"
    );

    let continued = workspace.run(&["-Rk", "shell"]);
    assert_eq!(continued.status.code(), Some(1));
    assert!(stdout(&continued).ends_with("(2/3) shell/second\n(3/3) shell/third\n"));
    assert_eq!(
        stderr(&continued),
        "output\ndiagnostics\nerror: shell/first failed\nerror: shell/second failed\n\
         error: 2 actions failed: shell/first, shell/second\n"
    );
}

#[test]
fn invalid_manifests_fail_before_execution() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        "version = 2\n[good]\ncommand = \"touch ran\"\n[bad]\ncommand = \"true\"\nunknown = true\n",
    );
    let result = workspace.run(&["-R", "shell"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(stderr(&result).contains("shell/.ci/manifest.toml: bad: unknown field"));
    assert!(!workspace.root.join("shell/ran").exists());
    assert!(stdout(&result).is_empty());
}

#[test]
fn manifest_symlinks_are_rejected() {
    let workspace = Workspace::new();
    workspace.repository("shell", "version = 2\n[lint]\ncommand = \"true\"\n");
    let manifest = workspace.root.join("shell/.ci/manifest.toml");
    fs::rename(&manifest, workspace.root.join("shell/manifest.toml")).unwrap();
    std::os::unix::fs::symlink("../manifest.toml", &manifest).unwrap();
    let result = workspace.run(&["-Q", "shell"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(stderr(&result).contains("must be a regular file"));
}

#[test]
fn actions_ignore_a_foreign_git_environment() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 2
[git-root]
command = 'test "$(git rev-parse --show-toplevel)" = "$PWD"'
"#,
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_lonerism-ci"));
    clean_git(&mut command);
    let result = command
        .current_dir(workspace.root.join("ci"))
        .env("GIT_DIR", workspace.root.join("ci/.git"))
        .env("GIT_WORK_TREE", workspace.root.join("ci"))
        .args(["-R", "shell"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr(&result));
}

#[test]
fn a_failure_does_not_wait_for_background_output() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 2
[background]
command = """
(sleep 2; echo late) &
echo early
exit 1
"""
"#,
    );
    let result = workspace.run(&["-R", "shell"]);
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(stderr(&result), "early\nerror: shell/background failed\n");
}
