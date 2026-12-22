# ADR-0007: One `unsafe` exception for Ctrl+C

- **Status:** Accepted
- **Date:** 2026-12-21
- **Decided by:** Founder (explicit approval, 2026-12-21)
- **Related:** WR-RS-08, session-1 §3.4 and AC-7

## Context

On Windows a process passes its "ignore Ctrl+C" state on to every process it starts. If the service is started in a new process group, or by a tool that ignores Ctrl+C, every session inherits that state and Ctrl+C pressed in the session does not stop the program. The only way to clear it is the Windows call `SetConsoleCtrlHandler(NULL, FALSE)`, which has no safe Rust wrapper. In an experiment outside the repository, Ctrl+C did not reach the process before the call and did after it.

## Options

1. An `unsafe` exception for this one call.
2. No exception; start the service without a new process group. In sessions opened from environments that ignore Ctrl+C, Ctrl+C does not work.

## Decision

Option 1. The call exists only in `crates/session/src/console.rs` and is made once, before the first session starts. The binding is Microsoft's `windows-sys` package (0.61, MIT/Apache), which was already in the dependency tree.

## Consequences

- The workspace setting `unsafe_code` went from `forbid` to `deny`; only this module carries `allow`.
- `apps/weavr/tests/standards.rs` turns red if it finds `unsafe` in another file.
- Updated files: `51` (WR-RS-08), `adr/README.md`.
