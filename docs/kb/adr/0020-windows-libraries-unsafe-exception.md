# ADR-0020: An `unsafe` exception for where Windows looks for libraries

- **Status:** Accepted
- **Date:** 2026-12-25
- **Decided by:** Founder
- **Related:** WR-RS-08, ADR-0007

## Context

The library that opens a pseudo terminal, `portable-pty`, first asks Windows for a `conpty.dll` by its bare name and uses what is built into Windows only if there is none. For a bare name Windows also looks in the folder of the program, in the current folder and in those of `PATH`. Weavr ships no such file, so one that is found there belongs to another program, and terminals would then depend on what else is installed. `portable-pty` has no setting for this, and the Windows call that narrows the search has no safe wrapper among our dependencies.

## Options

1. Right before the first terminal is opened, tell Windows to look for libraries in its own folder only: `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)`, one `unsafe` call that takes a number and no pointer.
2. Keep a changed copy of `portable-pty`. No `unsafe` of our own, but a copy to care for with every new version.
3. Ship a `conpty.dll` of our own beside the program. It is one more file to build, sign and update, and it is only found first, not alone.

## Decision

Option 1. The call exists only in `crates/session/src/console.rs`, the file of ADR-0007, so the number of files with an exception stays at three. If Windows refuses the call, no terminal is opened and the reason is shown.

## Consequences

- The setting holds for the whole life of the local service and cannot be taken back. The programs in the terminals do not inherit it.
- A library that is asked for by its full path is found as before. If it needs others that lie only in a folder of `PATH`, and does not say so itself, they are no longer found.
- If Weavr ever ships a `conpty.dll` of its own, it has to be loaded by its full path first.
- The test `the_pseudo_terminal_comes_from_windows_own_folder` turns red if another file is taken.
- Updated files: `51` (WR-RS-08), `adr/README.md`.
