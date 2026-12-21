# Lonerism CI

The shared development tool and GitHub Actions workflows for Lonerism. Run checks, tests and builds across the project's repositories using cargo ci.

## Requirements

- Rust 1.99 or newer, with Cargo
- Git
- Bash

Each target needs the tools its command calls.

## Workspace

Keep this repository and the ones you work on in the same directory:

```text
lonerism-dots/
├── ci/
├── shell/
├── dotfiles/
└── packages/
```

From `ci/`, once you have a clone of the shell:

```sh
cargo ci -Q
cargo ci -Q shell
cargo ci -C shell/qml
cargo ci -T shell/rust
cargo ci -B shell/plugin
```

The first command lists the repositories CI can find. The second lists the targets of `shell`. The remaining commands run a check, tests and a build.

A target takes the form `repository/name`. Leave the name out, as in `shell/`, to select every target of that category in the repository. With no targets, an operation runs across all available repositories.

CI uses the working trees on your machine, so you can run it before committing a change. Add `-d` to an operation to select targets affected by changed files:

```sh
cargo ci -Cd shell/
```

Use `cargo ci -h` for operations and `cargo ci -Ch` for the options of a particular operation.

CI also has its own manifest. You can run `cargo ci -C ci/` and `cargo ci -T ci/` from a clone of CI alone.

## Manifest

A repository makes itself available to CI with a regular file at `.ci/manifest.toml`, and its name must be listed in `config.toml` in the CI repository.

```toml
version = 1

[checks.qml]
description = "Check QML code"
command = "./.ci/checks/qml"
paths = ["qml/**/*.qml", "plugin/**"]

[tests.rust]
command = 'cargo test --workspace --locked -- "$@"'
filter = true

[builds.plugin]
command = "./.ci/build-plugin"

[builds.plugin.profiles.release]
command = "./.ci/build-plugin --release"
```

The `checks`, `tests` and `builds` tables are optional, but the manifest must define at least one target. Each target has a required `command`, run in the repository's root through Bash in strict mode. Use a multiline TOML string when a command takes more than one line.

The optional fields are:

- `description` appears when you query the target and names its job on GitHub. Otherwise, the job uses the target name.
- `workflow` assigns a target to `format`, `lint`, `test` or `build` on GitHub. By default, checks belong to `lint`, tests to `test` and builds to `build`. Set `workflow = "local"` for targets used only by local commands.
- `paths` determines when the target runs with `--changed`. Patterns are relative to the repository, with an optional leading `./`. A later pattern beginning with `!` excludes matching files. Without `paths`, the target always runs. Changes under `.ci/` select every target.
- `filter` enables test filtering. CI passes the filter as the first positional argument.
- `profiles` defines alternative commands for a build. Select one with `cargo ci -Bp release shell/plugin`.

A command succeeds when it exits with status zero. Checks and tests show the result and elapsed time, and print the command's output on failure. Builds show each target and stream the build command's output directly. Use `-v` to display the command itself and stream output for checks and tests.

## On GitHub

A component calls the reusable workflow in `.github/workflows/ci.yml` at a chosen revision of this repository. Pass the `workflow` input to select one group of targets for a workflow such as Build or Test. The default `all` selects every group available on GitHub. The reusable workflow checks out the CI revision and the component separately, selects targets from the manifest, and runs them as individual jobs. Pushes run the whole selected group. Pull requests select targets by changed files. The CI result job reports whether the selected targets succeeded.

Give each caller job a unique name so that its CI result can be required separately, for example `Build / CI result` and `Test / CI result`.

If the component needs a different environment, pass the `dockerfile` input with a path relative to its repository. Each target job builds an image using the Dockerfile's directory as the build context and runs CI in the image with both checkouts mounted. The image must provide Rust, Cargo, Bash, Git and the tools required by the component's targets. With no `dockerfile` input, targets run on the GitHub-hosted runner.

## License

Lonerism CI is licensed under the GNU General Public License, version 3 only (GPL-3.0-only).
