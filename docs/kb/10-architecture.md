# 10 · Architecture

> Last updated: 2027-01-01 (v1.7) · Related: ADR-0001, ADR-0002, ADR-0005, ADR-0014, ADR-0022, ADR-0023, ADR-0024, ADR-0031 · Technology stack: ADR-0006

## Summary

| Layer | Approach | Status |
| --- | --- | --- |
| Local core | One local service per device; it owns the processes, the session ids and the local permission checks | 🟡 |
| Surfaces | CLI, TUI, web, MCP; later desktop and mobile. All of them call the same commands | ✅ order (ADR-0002) · 🟡 structure |
| Process boundary | The CLI and the App talk to the core only over the local channel of a running service. They hold no server connection, no credentials and no policy decisions | ✅ 2026-12-22, decided by: founder (ADR-0014) |
| Server | The identity and team API and the message relay. Needed only with an account | 🟡 · closed source ✅ (ADR-0014) |
| Connection | The device connects out to the server (proposal: WSS, 443) | ✅ direction (WR-PRD-07) · 🟡 transport |
| Technology | Rust; CLI with Clap, TUI with Ratatui, desktop with GPUI, mobile with Flutter; SQLite on the device. Web client: TypeScript, React and xterm.js (OQ-25, closed) | ✅ 2026-12-21, decided by: founder (ADR-0006) |
| Way of working | Brainstorm → spec → plan → TDD → PR | ✅ the `main` rule and splitting into specs · 🟡 the rest (ADR-0004) |

The relay is a separate, closed service; only its protocol is described here.

## Context

```mermaid
flowchart LR
  subgraph A["Elif's device"]
    CLI["CLI / TUI"] --> DA["Local service"]
    AA["Local agent"] --> MA["MCP"] --> DA
  end
  WEB["Web client<br/>(browser)"] -->|"HTTPS / WSS"| R["Weavr service<br/>identity, team, relay"]
  DA -->|"Outbound WSS / 443"| R
  DB -->|"Outbound WSS / 443"| R
  subgraph B["Deniz's device"]
    DB["Local service"] --> I["Inbox"]
    I --> AD["Provider adapter"]
    AD --> AB["Target agent"]
    AB --> O["Draft and release gate"]
    O --> DB
  end
```

Arrows show which side opens the connection. Without an account only the device box is in use, and no connection is opened to the relay. Only if its user said yes to the daily count, the address of the service gets a few short messages a day, apart from everything in this picture (🟡, ADR-0024).

The web client is served by the same service, after login; a local web interface without an account is left to a later slice (OQ-02, closed).

## Repositories (✅ ADR-0014, ADR-0022)

| Repository | Holds | Public? |
| --- | --- | --- |
| `weavr` | The core: local service, sessions, adapters, policy, protocol, client library; the command line and terminal interface; this documentation | Yes |
| ~~`weavr-cli`~~ | ~~Command line and terminal interface~~: archived, superseded by ADR-0022 | Yes |
| `weavr-app` | Desktop app, Windows first | Yes |
| A closed repository | weavr.dev, the relay, the web client | No |

The boundary between the command line and the core stays, though both are in one repository (ADR-0022).

CLI and core are installed together; App and core are installed together. A fix in the core needs no change in the CLI or the App, and the other way round.

## Architecture principles

| Id | Principle | Status |
| --- | --- | --- |
| WR-ARC-01 | **The local service owns the processes.** Session processes survive when the interface closes. Ending a process is a separate command | 🟡 |
| WR-ARC-02 | **A surface carries no rules.** CLI, TUI, web and MCP call the same command and pass the same decision point. What one surface refuses, no other surface can accept | 🟡 · for the interface processes ✅ (ADR-0014) |
| WR-ARC-03 | **Local work does not depend on the network.** When the server cannot be reached, local sessions and local commands keep working. Without an account no connection to the server is opened | ✅ local commands work without an account (WR-PRD-01) · 🟡 no connection at all without an account; the update check of ADR-0017 is the one exception that comes by itself, and it can be turned off. It asks weavr.dev, and GitHub only when weavr.dev lists something newer (ADR-0023). After a yes of its user there is a second one, the daily count: it tells the server, at app.weavr.dev, version, system and mods of the gallery, without an identifier and on a connection that has nothing to do with an account (✅ 2026-12-26, decided by: founder: what it says, and that it is off until somebody says yes; 🟡 the rest, ADR-0024) |
| WR-ARC-04 | **The device opens the connection.** The local service does not listen for connections from an outside network. Every device connects out to the server. The one exception is the same network, for paired devices, once its person turned it on (ADR-0033, ✅ 2027-01-01, decided by: founder) | ✅ WR-PRD-07 |
| WR-ARC-05 | **The relay carries, it does not execute.** The relay runs no commands of its own, makes nothing up and stores no content, with one exception: a locked message may wait there for a computer that is away, for three days at most (ADR-0031). It carries permitted, approved requests; execution happens on the target device | 🟡 |
| WR-ARC-06 | **Checked twice.** The server checks permission before delivery; the target device checks before execution and before sending. Neither replaces the other | 🟡 |
| WR-ARC-07 | **The core does not depend on a provider.** Everything specific to a provider is in its adapter. An adapter reports what it does not support, with the reason | 🟡 |
| WR-ARC-08 | **A state change is a command.** Accepting a request, approving an answer, granting and revoking are explicit commands; each passes the permission check and produces a decision record | 🟡 |
| WR-ARC-09 | **Modules talk through contracts.** A module uses only the published interface of another module. Allowed dependencies have no cycles ([`13`](13-modules.md)) | 🟡 |
| WR-ARC-10 | **Rules live in a pure core.** Permission decisions and state transitions are written without network, disk or clock; time and ids are passed in | 🟡 |

## Components

| Component | What it owns | Limit |
| --- | --- | --- |
| CLI and TUI | Reading commands, selection, display | Holds no rules, no credentials and no server connection (ADR-0014); session processes are not tied to it |
| Local service | Process life cycle, virtual terminal, session id, local permission checks, inbox, the link to the relay and the device credential | Does not listen for connections from an outside network |
| Adapter | Exchanging questions, work and answers in the ways the provider supports | Says clearly what it does not support |
| MCP server | A narrow set of Weavr tools for local agents | Every tool call passes the same permission check |
| Web client | Screens for account, devices, team, inbox, approval and sharing | Holds no rules; sees terminal content only as far as the granted capability allows |
| Identity and team API | Account, device registration, team membership, grant records, revoking access | Does not collect users' keys for the agent provider |
| Message relay | Finding the connected device, checking permission, receipts | Runs no remote shell command; stores no content but locked messages that wait, for three days at most (ADR-0031) |
| What the service keeps | Lasting ids, memberships, grants, delivery state, decision records | Holds neither terminal screens nor content that it could open |

How components map to modules is in [`13`](13-modules.md).

## First run and reconnecting

1. The local service starts under the user's account. It talks to the local interface over a local channel open only to that user (proposal: a restricted named pipe on Windows, a user-private socket on Unix).
2. If the user does not log in, the flow ends here; every local feature works.
3. A user who wants to log in does so in a browser. The device name and the account are shown. Long-lived credentials are kept in the operating system's secure store.
4. The service connects with the device's identity. For sessions the user chose to share, only the alias, the session id, the provider type and the adapter features are sent.
5. If the connection drops, local terminals keep working. The service reconnects at growing intervals. Once connected, membership, grants and open requests are checked again.
6. If the user removes the device from the account, the connection is closed. Remote operations are refused until it is registered again; local use goes on.

## Where data lives

| Place | What is there? |
| --- | --- |
| Local | Project path, view, process id, user preferences, drafts, approved answers not delivered yet, receipts. Saving terminal history to disk is a separate user preference |
| Central | Account, device, team membership, alias and id of a shared session, grant records, message id, times, delivery state, decision records. Of the daily count, which needs a yes, only sums by day (🟡, ADR-0024). For three days at most, a locked message that waits for a computer, with its writer, its time, its team and the computers it is for (ADR-0031) |
| In transit | The content of the request and of the approved answer; if remote approval is on, the question and draft on their way to the owner's own client (🟡, OQ-13). The server keeps no lasting content queue (🟡, OQ-06); only a locked message may wait (ADR-0031) |

Data classes and how they are protected are in [`60`](60-security.md).

## Cross-cutting topics

| Topic | Approach |
| --- | --- |
| Authorization | Principles in `60`; capability catalogue and approval modes in the `policy` module's specs |
| Decision record | Every permission decision is recorded with the kind of operation, ids, time and reason code; content is not recorded (WR-SEC-07) |
| Time | Carried as UTC; rule code is given the clock (WR-ARC-10) |
| Errors | A structured error code and a text saying what, why and what to do (`50`, `30`) |
| Language | Code in English; user text from the message catalog (`50`) |
| Version compatibility | Envelopes are versioned; an incompatible version is refused before an agent runs (`50`) |

## Deliberately not done (🟡)

- **Message queues across several servers.** Connection routing is measured on a single server first.
- **Storing content on the server.** No lasting content queue is built until the need for offline delivery is proven.
- **Repeating rules in surfaces.** A surface validates in advance only to give early feedback; the real decision is in the core.
- **Empty module skeletons.** A module's folder is created when its first approved plan is carried out.

[Documentation index](../README.md) · [Modules](13-modules.md)
