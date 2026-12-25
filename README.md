# Lonerism CI

The shared action runner and GitHub Actions workflow for Lonerism. Each repository lists its actions in a manifest, and `cargo ci` runs them.

## Requirements

- Rust 1.99 or newer, with Cargo
- Git
- Bash

Each action needs the tools its command calls.

## Workspace

Keep this repository and the ones you work on in the same directory:

```text
lonerism-dots/
├── ci/
├── shell/
└── dotfiles/
```

Run `cargo ci` from `ci/`:

```sh
cargo ci -Q                    # list the actions of every repository
cargo ci -Qi shell/rust-test   # show one action in detail
cargo ci -R shell              # run the actions of a repository
cargo ci -R shell/rust-test    # run one action
cargo ci -R rust-test          # run it in every repository that has it
cargo ci -Rd shell             # run only what your changes affect
```

CI uses the working trees on your machine, so you can run it before committing a change. `cargo ci -h` lists the operations and `cargo ci -Rh` the options of one. The manual page has the rest: `man man/cargo-ci.1`.

## Manifest

A repository makes itself available to CI with a regular file at `.ci/manifest.toml`, and its name must be listed in `config.toml` in the CI repository.

```toml
version = 2

[rust-test]
description = "Run Rust tests"
command = 'cargo test --locked -- "$@"'
paths = ["src/**", "Cargo.toml", "Cargo.lock"]
filter = true

[app-release]
description = "Build the optimized application"
command = "cargo build --locked --release"
stream = true
manual = true
```

A table is an action, and its header is the action's name. A name has letters, digits, `-` and `_`, does not start with `-` and is not the name of a repository. `<what>-<action>` is the recommended form, like `rust-test`, and actions that do the same thing in several repositories should share a name.

| Field | Meaning |
|---|---|
| `command` | Required. Runs in the repository's root through Bash in strict mode, and succeeds when it exits with status zero |
| `description` | Appears in `cargo ci -Qi` |
| `paths` | The files the action depends on, used by `--changed`. Patterns are relative to the repository. The last matching pattern decides, and one beginning with `!` excludes. Without `paths`, the action always runs. A change under `.ci/` affects every action |
| `filter` | Accepts `--filter`. The command gets the filter as its first argument |
| `stream` | Shows the output as it comes. Without it, the output appears only after a failure |
| `manual` | Runs only when a target names the action, and never on GitHub |

## On GitHub

A component calls `.github/workflows/ci.yml` at a chosen revision of this repository. The workflow checks out that revision and the component, and runs every action that isn't manual as a job of its own. Pull requests run only the actions their changes affect. The CI result job reports whether all of them succeeded, so it's the one to require.

If the component needs a different environment, pass the `dockerfile` input with a path relative to its repository. Each job builds an image using the Dockerfile's directory as the build context and runs CI in the image with both checkouts mounted. The image must provide Rust, Cargo, Bash, Git and the tools the component's actions call. Without the input, actions run on the GitHub-hosted runner.

## License

Lonerism CI is licensed under the GNU General Public License, version 3 only (GPL-3.0-only).
