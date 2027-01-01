# 51 · Rust standards

> Last updated: 2027-01-01 (v1.6) · Status: 🟡 Proposal · Based on: ADR-0006, ADR-0014, ADR-0022 · General rules: [`50`](50-coding-standards.md) · Tests: [`54`](54-test-strategy.md)

This file says how the rules in `50` are applied in Rust. If the two disagree, `50` wins.

## Workspace

| Id | Rule |
| --- | --- |
| WR-RS-01 | **One Cargo workspace per repository** (one for the whole project until ADR-0014). The root `Cargo.toml` lists every package; versions, edition and shared dependencies are written once under `[workspace.package]` and `[workspace.dependencies]` |
| WR-RS-02 | **Module = package.** Each module in [`13`](13-modules.md) is its own package under `crates/<module>` (`weavr-session`, `weavr-adapter`, `weavr-protocol` …). A package's `[dependencies]` may not contain more than the table of allowed dependencies in `13`. A cycle is then a compile error, and a forbidden dependency shows as one line in review |
| WR-RS-03 | **The published interface opens from `lib.rs`.** Everything a package opens to the outside is given from the root with `pub use`; internal modules stay `pub(crate)`. Another package's internal path (`weavr_session::internal::…`) is not used |
| WR-RS-04 | **Executables live under `apps/`.** The package is called `weavr-cli` and the binary `weavr` (✅ 2026-12-21, decided by: founder). ~~One `weavr` binary holds the CLI, the TUI and the local service (`weavr daemon`); the relay is a separate binary in the same workspace~~: superseded by ADR-0014. The local service belongs to the core repository, ~~the CLI and TUI to `weavr-cli`~~ and so do the CLI and TUI (`apps/weavr`, ADR-0022), and the relay is not in a public repository |
| WR-RS-05 | **Core packages know no surface.** Packages under `crates/*` may not depend on Clap, Ratatui, GPUI or a web server framework; those belong only under `apps/*` |
| WR-RS-06 | **The toolchain is pinned.** `rust-toolchain.toml` names the channel and the components (`rustfmt`, `clippy`); the lowest supported Rust version is in the `rust-version` field |

## Code

| Id | Rule |
| --- | --- |
| WR-RS-07 | **Format and warnings.** `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` pass on every PR. A warning is silenced (`#[allow(...)]`) only with a reason and in the narrowest scope |
| WR-RS-08 | **`unsafe` is forbidden;** the workspace sets `unsafe_code = "deny"`. Where an operating-system call is needed, use a dependency that wraps it. An exception needs an ADR and stays in one file; the current exceptions are ADR-0007 and ADR-0020 (both `crates/session/src/console.rs`), ADR-0008 (`crates/client/src/platform.rs`, and since 2026-12-25 also the file of ADR-0010) and ADR-0010 and ADR-0032 (both `apps/core/src/platform.rs`). `apps/weavr/tests/standards.rs` turns red if it finds `unsafe` in another file. The desktop app has a workspace of its own with `unsafe_code = "forbid"`; its one exception is the package `crates/taskbar`, in `src/windows.rs` (ADR-0027), and `tests/standards.rs` there looks for others |
| WR-RS-09 | **Error types.** Library packages define their own error type with `thiserror` and map it to the contract's error code (`50` WR-CODE-17). `anyhow` is used only in `apps/*`, right before the error is shown to the user |
| WR-RS-10 | **A panic is not a control flow.** Production code does not use `unwrap()`, `expect()` or `panic!`; only tests do, and places where a comment shows the invariant may use `expect("reason")` |
| WR-RS-11 | **Time and ids are passed in.** The clock is behind a trait (`Clock`), and so is id generation. The core does not call `SystemTime::now()` (WR-CODE-08) |
| WR-RS-12 | **Async code uses Tokio** and exists only in the layer that does I/O. Rules and state transitions are synchronous, pure functions |
| WR-RS-13 | **Logs are written with `tracing`.** Fields are structured; a field that carries content (question, answer, terminal output, file path) is never given to the log (WR-SEC-07). Types that hold a confidential value are masked in `Debug` output |
| WR-RS-14 | **User text comes from the catalog.** Text in command output is produced from a message catalog key (WR-UI-08); the catalog format is chosen in the first surface plan |
| WR-RS-15 | **Contract types are defined with `serde`** and ignore unknown fields (WR-CODE-18); a missing required field is a parse error (WR-CODE-13) |

## Tests

| Id | Rule |
| --- | --- |
| WR-RS-16 | **Unit tests** are in the same file, in `#[cfg(test)] mod tests`; **component tests** are in the package's `tests/` folder. A test's name says the behaviour and carries the rule's id: `wr_sec_02_reopened_session_does_not_inherit_grant` |
| WR-RS-17 | **Tests for one operating system** are separated with `#[cfg(windows)]` or `#[cfg(unix)]`; tests for the first verified operating system run on that system in CI |
| WR-RS-18 | **Real-provider and two-device tests** do not run by default; they are marked with a feature flag (`--features live`) or `#[ignore]` |
| WR-RS-19 | **Contract examples** are kept as JSON files under `crates/protocol/tests/fixtures/`; examples of old versions are not deleted |

## Choosing a dependency

Adding a package is asked of the founder (`02` rule 7). The agreed ones are in ADR-0006. A new dependency's licence and state of maintenance are written in the PR; a package with an unknown licence is not added.

[Documentation index](../README.md) · [Coding standards](50-coding-standards.md)
