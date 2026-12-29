# Contributing to Weavr

Weavr is in early development. Start with the [documentation index](docs/README.md). The full working rules are in the [working guide](docs/kb/02-working-guide.md); this page is the short version. Everything in the repository is in English.

## What is welcome right now

- Bug reports with the steps to see them, and small fixes.
- Missing test cases and unclear permission rules in the specs.
- Corrections to examples, wording and links.
- Evidence for an [open decision](docs/kb/90-open-decisions.md), such as an experiment with a terminal library or an agent provider.

Typo fixes, examples and reproducible tests can come directly as a pull request. A change to the protocol, the permission model or a module boundary starts as a design discussion and a spec.

## How a change moves

1. **Spec.** What will be built and why, in `docs/specs/`. One module, one slice.
2. **Plan.** How it will be built, in `docs/plans/`, after the spec is approved.
3. **Tests first.** Write a failing test, make it pass, then tidy.
4. **Pull request.** Never commit, push or merge directly to `main`.

Changes that do not alter behavior (a typo, a one-line obvious fix) skip the spec; say so in the pull request.

## Running the tests

```sh
cargo build -p weavr-core -p weavr-cli --bins --examples
cargo test --workspace
```

Tests with two accounts need the relay and a PostgreSQL database. The relay is a closed service and not part of this repository; without it those tests print a line that starts with `SKIPPED:` and pass. Say in the pull request that they were skipped; a maintainer runs them with `WEAVR_TEST_RELAY` and `WEAVR_TEST_DATABASE_URL`.

## What runs on your pull request

The workflow [`checks`](.github/workflows/checks.yml) runs on Windows, on Linux (x86_64 and ARM64) and on macOS (Intel; machines with Apple silicon are too scarce to wait for, so each release is tested there afterwards). A change of documents alone skips the systems. If you are new here, it starts after a maintainer says yes; you need to do nothing for that. A pull request can be merged when its last job, `checks`, is green.

| What | On | The same on your computer |
| --- | --- | --- |
| Format | Linux | `cargo fmt --all --check` (`cargo fmt --all` repairs it) |
| The wiki: headers, links, both languages, commands and options | Linux | `python docs/wiki/check/check.py` |
| The title is a Conventional Commit, and no commit message carries an attribution line (`Co-authored-by:`, `Generated with`) | Linux | `git log main..` |
| Licences, known vulnerabilities, where packages come from | Linux | `cargo deny check` ([cargo-deny](https://github.com/EmbarkStudios/cargo-deny), with [deny.toml](deny.toml)) |
| Lints | every system | `cargo clippy --workspace --all-targets -- -D warnings` |
| Tests | every system | the two commands above |
| Typing in a terminal that somebody shares, which is closed in every release | Linux x86_64, the command on Windows | `cargo test -p weavr-types -p weavr-policy --features share-to-type`, then `cargo test -p weavr-core -p weavr-cli --lib --features weavr-core/share-to-type,weavr-cli/share-to-type`; on Windows also `cargo test -p weavr-cli --test sharing_live --features share-to-type`, which leaves a `weavr` with it in `target` |
| Deciding on a teammate's question from a browser, which is closed in every release: `answer-in-browser` | Linux x86_64 | `cargo test -p weavr-types -p weavr-policy --features answer-in-browser`, then `cargo test -p weavr-core -p weavr-cli --lib --features weavr-core/answer-in-browser,weavr-cli/answer-in-browser` |
| Locking a team's messages between its computers, which is closed in every release until all of it is there: `lock-messages` | Linux x86_64 | As the line above, with `lock-messages` |
| The installer installs your build and updates one | every system | `sh install/test-install.sh target/debug/weavr`; on Windows `powershell -NoProfile -File install\test-install.ps1 -Exe target\debug\weavr.exe` |
| The newest release becomes your build | every system | `python install/test-update.py <archive of the release> <archive of your build> <commit>` |

Most tests that drive a real terminal are written for Windows and run only there; you need not have one: the checks run them, on three machines that share the work ([ci/part.py](ci/part.py)). The summary of the run names the tests with two accounts that were skipped. Rust is held at one version by [rust-toolchain.toml](rust-toolchain.toml), so a new compiler never turns your pull request red.

## What a merge releases

A merge into `main` that changes the program or its installers is a release; there is nothing to prepare. The workflow [`publish`](.github/workflows/publish.yml) builds it, tests it and puts it out twice: as a release of its own that stays, `v1.0.N`, with notes, `SHA256SUMS` and `manifest.json`, from which weavr.dev takes new versions, and then on the rolling pre-release `edge`. The build for Apple silicon is [added later](.github/workflows/apple-silicon.yml), in the same order. Each build is [attested](https://docs.github.com/en/actions/concepts/security/artifact-attestations) by the run that made it before it goes out; if that fails, it does not (ADR-0021).

- **The number** counts up by itself. For a new feature or a break, raise `version` in `Cargo.toml` in the same pull request: the merge then gets that number.
- **The list of changes** is made of the titles of the pull requests since the numbered release before, so a title is also a line that people read.
- **A tag** `vX.Y.Z` that a maintainer pushes makes a release, too, with all five builds at once; it has to match `Cargo.toml` in that commit. One with a suffix (`v1.1.0-rc.1`) becomes a pre-release and belongs on a branch: `main` never carries a suffix. The merge after a tag gets a higher number than that tag.
- **A run that broke off** goes on with "Re-run failed jobs". Installed copies wait until it is repaired.
- **Names and builds never change.** From the version with `update-3` on, installed copies look for `v<number>`, `SHA256SUMS` and `weavr-<number>-<system>.zip` or `.tar.gz`, and compare the SHA-256 there with that of weavr.dev. One number has one build for each system.

The rules are in [ci/release.py](ci/release.py), [ci/manifest.py](ci/manifest.py) and [install/version.py](install/version.py), with their tests beside them: `python ci/test-release.py`, `python ci/test-manifest.py`, `python install/test-version.py`.

## Branches and commits

- Branch from `main`: `feature/<github-user>/<short-description>` or `fix/<github-user>/<short-description>`. Lowercase, ASCII, hyphens.
- Use Conventional Commits for commit and pull request titles: `feat(policy): …`, `fix(session): …`, `docs(kb): …`, `docs(spec): …`, `test: …`, `ci: …`. The title says what changed.
- Keep each change focused on one problem.

## In every pull request

1. Use fictional accounts and synthetic terminal output in examples. Keep credentials, real terminal histories and personal data out of the repository; the full list is under [what never enters the repository](docs/kb/02-working-guide.md#what-never-enters-the-repository).
2. Update the relevant spec or knowledge-base file, and the README if the user experience changes. Knowledge-base changes go in their own pull request.
3. Describe the expected behavior, what you checked, and anything still untested.
4. For permission changes, describe what happens if access expires or is revoked while a request is pending.
5. If an AI tool helped, say which behavior you verified yourself and which tests you ran. Responsibility stays with you.

For sensitive findings, do not open an issue: use GitHub's private vulnerability report on this repository (Security → Report a vulnerability).
