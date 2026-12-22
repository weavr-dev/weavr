# ADR-0006: Technology stack

- **Status:** Accepted
- **Date:** 2026-12-21
- **Decided by:** Founder
- **Related:** OQ-01 (closed), OQ-25, ADR-0002, `51`

## Context

Language and frameworks were an open decision. The local service has to run a stable virtual terminal on Windows, the CLI has to ship as a single file, and the desktop app has to be able to use the same core.

## Decision

| Component | Technology |
| --- | --- |
| Weavr Core | Rust |
| Weavr CLI | Rust + Clap |
| Weavr TUI | Ratatui |
| Weavr Desktop | Rust + GPUI |
| Weavr Mobile | Flutter |
| Database on the device | SQLite |

The relay is a separate, closed service; only its protocol is described here. The web client's technology was outside this decision (OQ-25, closed since: TypeScript, React and xterm.js).

## Consequences

- The local service, CLI, TUI, MCP server and desktop app are written in the same language as the relay; the `protocol` and `policy` modules run the same code on the device and on the server.
- Modules become Rust packages (crates); allowed dependencies are enforced by the Cargo dependency list (`51`).
- The mobile app does not use the Rust core directly; it talks through the server API and the `protocol` contract. If shared Rust code is needed on mobile, that is considered separately.
- Version, licence and support on the target operating systems of the frameworks for desktop and mobile are recorded before their step (B7, B8) (`50` → Dependencies).
- Updated files: `10`, `11`, `30`, `50`, `51`, `54`, `90`.
