# ADR-0032: An `unsafe` exception for keeping Windows awake

- **Status:** Accepted
- **Date:** 2027-01-01
- **Decided by:** Founder
- **Related:** WR-RS-08, ADR-0008, ADR-0010, `session-17`

## Context

While an agent works, the computer shall not go to sleep by itself (`session-17`). macOS and Linux bring a program that does this as long as it runs. Windows brings none, and the call for it has no safe wrapper among our dependencies.

## Options

1. Two calls of our own: `SetThreadExecutionState`, which takes a number and no pointer, and `GetSystemPowerStatus`, which fills a structure of ours and tells whether the computer is plugged in.
2. A hidden `powershell` that makes the same calls. No `unsafe` of our own, but ADR-0008 turned this way down before: security software is suspicious of it, it does not work where PowerShell is restricted, and it takes about 80 MB while an agent works.
3. A new dependency that wraps the calls.

## Decision

Option 1. The calls stand in `apps/core/src/platform.rs`, the file of ADR-0010, so the number of files with an exception does not grow.

## Consequences

- The wish belongs to a thread of its own and ends with it, also when the service ends in whatever way.
- The switch is on at first (✅ 2027-01-01, decided by: founder), and the notes of the release say so.
- Updated files: `51` (WR-RS-08), `adr/README.md`.
