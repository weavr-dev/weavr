# ADR-0010: Identity of the calling process on the local channel (OQ-19)

- **Status:** 🟡 Accepted under delegated approval (founder, 2026-12-21)
- **Decided by:** Founder (delegated)
- **Related:** OQ-19, `policy-1` §11 question 6, ADR-0007, ADR-0008, WR-RS-08

## Context

Granting, revoking and the inbox gates are a person's decision. An agent running in a session could run `weavr grant` or `weavr inbox release` itself, which would bypass the person's gate (WR-SEC-08).

## Decision

The local service gets the identity of the process at the other end of the local channel from the operating system: `GetNamedPipeClientProcessId` on Windows, the socket credential (`peer_cred`) on Unix. If that process descends from a session the service manages, grant and gate commands are refused with `refused_from_session`. If the identity cannot be obtained, the command is refused too (`caller_unverified`).

The Windows call is unsafe code. It is added to the module opened by ADR-0008, `apps/weavr/src/platform.rs`, with its reason next to it. There is no unsafe code anywhere else (`standards.rs`).

## Consequences

- The user runs these commands in a terminal outside Weavr sessions. The error message says so.
- A malicious program under the same user account can read the credential from the operating system's secure store and go to the server directly. This decision is a gate, not a hard boundary. It is reviewed again before B5 (giving work) opens.
- Process ids can be reused; the walk up the process tree is limited and stops at a loop.
