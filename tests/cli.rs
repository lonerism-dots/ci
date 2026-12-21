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
        fixture.repository("ci", "version = 1\n[checks.format]\ncommand = \"true\"\n");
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
fn usage_and_operation_help() {
    let workspace = Workspace::new();
    let result = workspace.run(&[]);
    assert_eq!(result.status.code(), Some(2));
    assert_eq!(
        stderr(&result),
        "error: no operation specified (use -h for help)\n"
    );
    let help = workspace.run(&["-Bh"]);
    assert!(help.status.success());
    assert!(stdout(&help).contains("usage:  cargo ci {-B --build}"));
    assert!(stdout(&help).contains("--profile"));
    assert!(!stdout(&help).contains("--filter"));
}

#[test]
fn discovery_requires_a_git_root_and_manifest_in_an_allowed_directory() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        "version = 1\n[checks.format]\ncommand = \"true\"\n",
    );
    workspace.repository("unlisted", "version = 1");
    workspace.write("dotfiles/.ci/manifest.toml", "version = 1");
    workspace.repository("missing", "version = 1");
    fs::remove_file(workspace.root.join("missing/.ci/manifest.toml")).unwrap();

    let result = workspace.run(&["-Q"]);
    assert!(result.status.success());
    assert_eq!(stdout(&result), "ci\nshell\n");
    assert!(!workspace.run(&["-C", "unlisted/"]).status.success());
    assert!(!workspace.run(&["-C", "dotfiles/"]).status.success());
}

#[test]
fn query_matrix_names_and_groups_targets_for_github() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 1
[checks.format]
description = "Check formatting"
command = "true"
workflow = "format"
paths = ["src/**"]
[checks.resources]
description = "Verify resources"
command = "true"
workflow = "build"
paths = ["assets/**"]
[checks.source]
command = "true"
paths = ["src/**"]
[tests.unit]
description = "Run unit tests"
command = "true"
paths = ["src/**"]
[builds.app]
description = "Build application"
command = "true"
paths = ["src/**"]
[builds.preview]
command = "true"
workflow = "local"
paths = ["assets/**"]
"#,
    );
    let result = workspace.run(&["-Q", "--json", "shell"]);
    assert!(result.status.success(), "{}", stderr(&result));
    let matrix: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        matrix,
        serde_json::json!({"include": [
            {"operation": "--check", "target": "shell/format", "name": "Check formatting", "workflow": "format"},
            {"operation": "--check", "target": "shell/resources", "name": "Verify resources", "workflow": "build"},
            {"operation": "--check", "target": "shell/source", "name": "source", "workflow": "lint"},
            {"operation": "--test", "target": "shell/unit", "name": "Run unit tests", "workflow": "test"},
            {"operation": "--build", "target": "shell/app", "name": "Build application", "workflow": "build"},
            {"operation": "--build", "target": "shell/preview", "name": "preview", "workflow": "local"}
        ]})
    );
    assert!(workspace.run(&["-B", "shell/preview"]).status.success());

    workspace.commit("shell");
    workspace.write("shell/assets/resource.txt", "updated resource");
    workspace.commit("shell");
    let result = workspace.run(&["-Qd", "--base", "HEAD^1", "--json", "shell"]);
    assert!(result.status.success(), "{}", stderr(&result));
    let changed: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        changed["include"],
        serde_json::json!([
            {"operation": "--check", "target": "shell/resources", "name": "Verify resources", "workflow": "build"},
            {"operation": "--build", "target": "shell/preview", "name": "preview", "workflow": "local"}
        ])
    );
}

#[test]
fn changed_paths_select_uncommitted_and_deleted_files() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 1
[checks.qml]
command = "echo qml"
paths = ["src/**/*.qml", "!src/generated/**"]
[checks.rust]
command = "echo rust"
paths = ["**/*.rs"]
"#,
    );
    workspace.write("shell/src/main.qml", "content");
    workspace.write("shell/src/generated/skip.qml", "content");
    workspace.commit("shell");
    workspace.write("shell/src/generated/skip.qml", "edited");
    let result = workspace.run(&["-Qd", "--json", "shell"]);
    assert!(result.status.success(), "{}", stderr(&result));
    assert_eq!(stdout(&result), "{\"include\":[]}\n");

    workspace.write("shell/src/new.qml", "untracked");
    let result = workspace.run(&["-Qd", "--json", "shell"]);
    assert!(stdout(&result).contains("shell/qml"));
    assert!(!stdout(&result).contains("shell/rust"));
    fs::remove_file(workspace.root.join("shell/src/new.qml")).unwrap();
    fs::remove_file(workspace.root.join("shell/src/main.qml")).unwrap();
    assert!(stdout(&workspace.run(&["-Qd", "--json", "shell"])).contains("shell/qml"));

    workspace.commit("shell");
    assert!(
        stdout(&workspace.run(&["-Qd", "--json", "--base", "HEAD^1", "shell"]))
            .contains("shell/qml")
    );
    assert!(
        !workspace
            .run(&["-Cd", "--base", "missing-ref", "shell/"])
            .status
            .success()
    );
}

#[test]
fn executes_profiles_filters_and_multiple_repositories() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 1
[builds.plugin]
command = "echo debug"
[builds.plugin.profiles.release]
command = "echo release"
[tests.rust]
command = 'printf "filter=%s\n" "$@"'
filter = true
[tests.qml]
command = "true"
[checks.format]
command = "echo format"
"#,
    );
    workspace.repository(
        "dotfiles",
        "version = 1\n[checks.format]\ncommand = \"true\"\n",
    );

    let build = workspace.run(&["-Bpv", "release", "shell/plugin"]);
    assert!(!build.status.success());
    let build = workspace.run(&["-Bvp", "release", "shell/plugin"]);
    assert!(build.status.success(), "{}", stderr(&build));
    assert!(stdout(&build).contains("release"));
    let tests = workspace.run(&["-Tvf", "config with spaces", "shell/rust"]);
    assert!(tests.status.success());
    assert!(stdout(&tests).contains("filter=config with spaces"));
    assert!(
        !workspace
            .run(&["-Tf", "config", "shell/qml"])
            .status
            .success()
    );
    let checks = workspace.run(&["-C", "shell/format", "dotfiles/format"]);
    assert!(checks.status.success());
    assert!(stdout(&checks).contains("2 passed, 0 failed"));
}

#[test]
fn builds_stream_output_without_a_check_summary() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 1
[builds.plugin]
command = 'echo built plugin; echo compiler output >&2'
[builds.plugin.profiles.release]
command = 'echo built release plugin'
[builds.shaders]
command = 'echo built shaders'
"#,
    );

    let build = workspace.run(&["-B", "shell/plugin"]);
    assert!(build.status.success());
    assert_eq!(
        stdout(&build),
        ":: Building 1 target...\n(1/1) shell/plugin\nbuilt plugin\n"
    );
    assert_eq!(stderr(&build), "compiler output\n");

    let build = workspace.run(&["-Bp", "release", "shell/plugin"]);
    assert!(build.status.success());
    assert_eq!(
        stdout(&build),
        ":: Building 1 target...\n(1/1) shell/plugin\nbuilt release plugin\n"
    );

    let build = workspace.run(&["-B", "shell/plugin", "shell/shaders"]);
    assert!(build.status.success());
    assert_eq!(
        stdout(&build),
        ":: Building 2 targets...\n(1/2) shell/plugin\nbuilt plugin\n(2/2) shell/shaders\nbuilt shaders\n"
    );
}

#[test]
fn failed_builds_stop_unless_keep_going_is_requested() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 1
[builds.fail]
command = 'echo failure >&2; exit 1'
[builds.next]
command = 'echo built next'
"#,
    );

    let stopped = workspace.run(&["-B", "shell/"]);
    assert_eq!(stopped.status.code(), Some(1));
    assert_eq!(
        stdout(&stopped),
        ":: Building 2 targets...\n(1/2) shell/fail\n"
    );
    assert_eq!(stderr(&stopped), "failure\n");

    let continued = workspace.run(&["-Bk", "shell/"]);
    assert_eq!(continued.status.code(), Some(1));
    assert_eq!(
        stdout(&continued),
        ":: Building 2 targets...\n(1/2) shell/fail\n(2/2) shell/next\nbuilt next\n"
    );
    assert_eq!(stderr(&continued), "failure\n");
}

#[test]
fn failed_commands_preserve_output_and_stop_unless_keep_going_is_requested() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 1
[checks.fail]
command = '''
echo first
echo second >&2
false
echo hidden
'''
[checks.pass]
command = "echo successful"
"#,
    );
    let stopped = workspace.run(&["-C", "shell/"]);
    assert_eq!(stopped.status.code(), Some(1));
    assert_eq!(stderr(&stopped), "first\nsecond\n");
    assert!(stdout(&stopped).contains("1 not run"));

    let continued = workspace.run(&["-Ck", "shell/"]);
    assert_eq!(continued.status.code(), Some(1));
    assert!(stdout(&continued).contains("1 passed, 1 failed"));
    assert!(!stdout(&continued).contains("successful"));
}

#[test]
fn invalid_manifests_fail_before_execution() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        "version = 1\n[checks.bad]\ncommand = \"touch ran\"\nunknown = true\n",
    );
    let result = workspace.run(&["-C", "shell/"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(stderr(&result).contains("unknown field"));
    assert!(!workspace.root.join("shell/ran").exists());
    assert!(!stdout(&result).contains(":: Running"));
}

#[test]
fn discovery_accepts_linked_worktrees() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        "version = 1\n[checks.format]\ncommand = \"true\"\n",
    );
    workspace.commit("shell");
    git(
        &workspace.root.join("shell"),
        &["worktree", "add", "--detach", "../dotfiles"],
    );
    let query = workspace.run(&["-Q"]);
    assert!(query.status.success(), "{}", stderr(&query));
    assert_eq!(stdout(&query), "ci\nshell\ndotfiles\n");
    assert!(workspace.run(&["-C", "dotfiles/format"]).status.success());
}

#[test]
fn changed_mode_includes_new_repositories_without_commits() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        "version = 1\n[checks.format]\ncommand = \"true\"\npaths = [\"**/*.rs\"]\n",
    );
    let result = workspace.run(&["-Qd", "--json", "shell"]);
    assert!(result.status.success(), "{}", stderr(&result));
    assert!(stdout(&result).contains("shell/format"));
}

#[test]
fn empty_manifests_are_rejected() {
    let workspace = Workspace::new();
    workspace.repository("shell", "version = 1\n");
    let result = workspace.run(&["-Q", "--json", "shell"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(stderr(&result).contains("manifest contains no targets"));
    assert!(stdout(&result).is_empty());
}

#[test]
fn manifest_symlinks_are_rejected() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        "version = 1\n[checks.format]\ncommand = \"true\"\n",
    );
    let manifest = workspace.root.join("shell/.ci/manifest.toml");
    fs::rename(&manifest, workspace.root.join("shell/manifest.toml")).unwrap();
    std::os::unix::fs::symlink("../manifest.toml", &manifest).unwrap();
    let result = workspace.run(&["-Qd", "--json", "shell"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(stderr(&result).contains("must be a regular file"));
}

#[test]
fn relative_path_patterns_support_a_leading_dot() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 1
[checks.qml]
command = "true"
paths = ["./src/**", "!./src/generated/**"]
"#,
    );
    workspace.write("shell/src/generated/skip", "initial");
    workspace.commit("shell");
    workspace.write("shell/src/generated/skip", "edited");
    let skipped = workspace.run(&["-Qd", "--json", "shell"]);
    assert!(skipped.status.success());
    assert_eq!(stdout(&skipped), "{\"include\":[]}\n");
    workspace.write("shell/src/new.qml", "untracked");
    let selected = workspace.run(&["-Qd", "--json", "shell"]);
    assert!(selected.status.success());
    assert!(stdout(&selected).contains("shell/qml"));
}

#[test]
fn discovery_and_targets_ignore_foreign_git_environment() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 1
[checks.git]
command = 'test "$(git rev-parse --show-toplevel)" = "$PWD"'
"#,
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_lonerism-ci"));
    clean_git(&mut command);
    let result = command
        .current_dir(workspace.root.join("ci"))
        .env("GIT_DIR", workspace.root.join("ci/.git"))
        .env("GIT_WORK_TREE", workspace.root.join("ci"))
        .args(["-C", "shell/git"])
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr(&result));
    assert!(stdout(&result).contains("shell/git"));
}

#[test]
fn failed_command_does_not_wait_for_background_output() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 1
[checks.background]
command = '''
(sleep 2; echo late) &
echo early
exit 1
'''
"#,
    );
    let result = workspace.run(&["-C", "shell/background"]);
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(stderr(&result), "early\n");
}

#[test]
fn failure_output_is_preserved_across_buffer_boundaries() {
    let workspace = Workspace::new();
    workspace.repository(
        "shell",
        r#"
version = 1
[checks.large-log]
command = 'printf "%20000s" x; exit 1'
"#,
    );
    let result = workspace.run(&["-C", "shell/large-log"]);
    assert_eq!(result.status.code(), Some(1));
    let log = stderr(&result);
    assert_eq!(log.len(), 20_001);
    assert!(log.ends_with("x\n"));
}
