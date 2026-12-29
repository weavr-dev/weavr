# ADR-0014: Four repositories and the process boundary; the server is closed source

- **Status:** Accepted · the repository `weavr-cli` superseded by: ADR-0022
- **Date:** 2026-12-22
- **Decided by:** Founder
- **Related:** WR-PRD-01, WR-PRD-09 (superseded), WR-ARC-02, WR-RS-01, WR-RS-04, ADR-0002, ADR-0003, ADR-0006

## Context

One repository held everything: the core, the interfaces, the relay and the web client. A desktop app is coming, and it needs the same core as the command line. A fix in the core should not force a change in the interfaces, or the other way round. The server runs the whole flow for all teams; the founder decided that its code stays private, to lower the risk to the data of every team.

## Options

1. **Keep one repository.** Simple to change together, but the server stays next to public code, and interfaces and core grow into each other.
2. **Split by program, share the core as a library.** Each interface would hold its own connection, credentials and decisions, so every core fix would mean a new release of each interface.
3. **Split by program, and talk to a running core.** Interfaces are separate processes that use the core only through its local channel.

## Decision

Option 3, with four repositories:

| Repository | Holds | Public? |
| --- | --- | --- |
| `weavr` | The core: local service, sessions, adapters, policy, protocol, client library | Yes |
| `weavr-cli` | Command line and terminal interface | Yes |
| `weavr-app` | Desktop app, Windows first | Yes |
| A closed repository | weavr.dev, the relay, the web client | No |

1. CLI and App talk to the core only over the local channel of a running service.
2. The interface processes hold **no server connection, no credentials and no policy decisions**. The core does all three.
3. A fix in the core needs no change in the CLI or the App, and the other way round.
4. CLI and core are installed together. App and core are installed together.
5. The relay and the web client are closed source. Nothing about their inside goes into a public repository.

## Consequences

- **Hosting your own server is not offered.** Earlier statements that a team can host its own server are superseded: WR-PRD-09, the "on your own server" model in `11`, and the self-hosting test for v1.0 in `14`. Teams depend on the Weavr service; local use does not (WR-PRD-01).
- People cannot read the server's code to check what it does. The public protocol, the device's own checks (WR-ARC-06) and encryption of live terminals (WR-SEC-13) therefore matter more, and documents must say plainly what the server can see (`60`).
- The local channel becomes a contract between separately released programs: it is versioned, and mismatched versions give a clear error (WR-CODE-13, WR-CODE-18).
- Apache-2.0 (ADR-0003) covers the three public repositories.
- To watch: how packages and binaries are divided and named between the repositories is settled in the plan of the split, not here.
- Updated files: `00`, `01`, `02`, `10`, `11`, `13`, `14`, `51`, `60`, `90`.
