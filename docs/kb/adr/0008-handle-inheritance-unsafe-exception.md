# ADR-0008: A second `unsafe` exception for inheriting standard handles

- **Status:** Accepted
- **Date:** 2026-12-21
- **Decided by:** Founder
- **Related:** WR-RS-08, ADR-0007, session-1 §3.1 item 1

## Context

On Windows a process passes all of its inheritable handles to the processes it starts, and Rust keeps inheritance on when it starts a process. If the service is not running, `weavr` starts it in the background. The service then holds `weavr`'s output pipe open for its whole life, and in a use such as `weavr sessions --json | other-program` the reading side never finishes. All end-to-end tests hung because of this, and it was reproduced outside the tests too. There is no safe Rust way to turn inheritance off.

## Options

1. Right before starting the service, clear the inheritance flag of `weavr`'s own standard input, output and error handles with `SetHandleInformation` (one `unsafe` call).
2. Start the service with PowerShell `Start-Process`. It needs no `unsafe`, but it delays the first start by about a second, cannot start the service at all where PowerShell is restricted, is a behaviour security software is suspicious of, and cannot control whether the service leaves the terminal's job object.

## Decision

Option 1. The call exists only in `crates/client/src/platform.rs` (since ADR-0014 split the surfaces from the service; before, `apps/weavr/src/platform.rs`) and runs on the path that starts the service.

**Extended 2026-12-25 (🟡 under delegated approval):** clearing the three standard handles is not enough. When a script runs `weavr` and keeps what it prints, the script's own output is a fourth handle that `weavr` was handed without being told of it, and the service held that one open. The service now closes, before it opens anything itself, every handle it was handed except its own standard three. This is done in the service and not in `weavr`: at its start a handle that may be handed on can only have come from outside, while a surface may be starting other programs at that moment. The calls (`GetStdHandle`, `GetProcessHandleCount`, `GetHandleInformation`, `CloseHandle`) are in `apps/core/src/platform.rs`, the file of ADR-0010.

## Consequences

- `apps/weavr/tests/standards.rs` allows `unsafe` only in the two files of ADR-0007 and ADR-0008.
- The tests `autostart_through_a_pipe_does_not_keep_the_pipe_open` and `autostart_in_a_script_does_not_keep_the_scripts_output_open` catch the problem without hanging.
- If `weavr` later starts another process that must inherit its output, it has to be tested that this change does not affect that process.
- Updated files: `51` (WR-RS-08), `adr/README.md`.
