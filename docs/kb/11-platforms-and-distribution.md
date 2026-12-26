# 11 · Platforms and distribution

> Last updated: 2026-12-26 (v1.3) · Related: ADR-0001, ADR-0002, ADR-0014, ADR-0017, ADR-0021, ADR-0023

## Surfaces and their order (✅ WR-PRD-05)

| Order | Surface | Account needed? | What does it offer? | Step |
| --- | --- | --- | --- | --- |
| 1 | CLI and TUI | No | All of local session management; team and sharing commands after login | From B1 |
| 1 | MCP | No | Weavr tools for local agents | From B2 |
| 1 | Web | Yes (OQ-02, closed) | Account, devices, team, inbox, approval and sharing; later view and control | From B3 |
| 2 | Desktop (Windows, Linux, macOS) | No | What the CLI and web do, in one application with a better experience. Windows comes first (ADR-0014) | B7 |
| 3 | Mobile (iOS, Android) | Yes | Notifications, inbox, approval; later view and control | B8 |

Technology: CLI with Clap, TUI with Ratatui, desktop with GPUI, mobile with Flutter (ADR-0006); web client with TypeScript, React and xterm.js (OQ-25, closed).

Rules:

1. **Surface order is not feature order.** A new capability is delivered in the CLI and web first. Desktop and mobile carry proven behaviour and add no rules (WR-ARC-02).
2. **The web is responsive from day one.** Until the mobile app exists, a phone's browser is fully usable for the inbox; approval can be given from the phone if remote approval is on at the target device (WR-UI-06).
3. **The core is tested without a surface.** Desktop and mobile get their own releases only once the core contract is stable.
4. **Operating systems.** Windows is verified first (🟡, OQ-14). Other platforms are announced on the basis of test results; an unverified platform is not listed as supported.

## Ways of running

| Model | For whom? | What does it take? |
| --- | --- | --- |
| **Local** | Users without an account | Only the installation. No connection to the relay. Model providers keep their own connection needs |
| ~~**On your own server**~~ | ~~A team that runs its own server~~ | **Not offered. Superseded by ADR-0014** (✅ 2026-12-22, decided by: founder): the relay and the web client are closed source |
| **Weavr service** | Users with an account, and teams | The user installs the program and logs in. Weavr runs the service. Pricing is open |

## Installation and updates

- CLI and core are installed together; App and core are installed together (ADR-0014).
- The program checks weavr.dev for a newer release, verifies the download against its SHA-256 and installs it. An update never ends a running service or its sessions by itself, and updating can be turned off (ADR-0017).
- An update is installed only if the release at GitHub names the same SHA-256 for that version and system (✅ 2026-12-26, decided by: founder, ADR-0023). Every version that weavr.dev offers therefore needs a release with its own number at GitHub, and the addresses there do not change. Where GitHub is blocked, a new version is installed by hand.
- The files for Windows are not signed for now, so Windows may warn about an unknown publisher. The builds that people get are to carry an attestation: whoever checks it learns which workflow built the file, and from which commit (✅ 2026-12-26, decided by: founder, ADR-0021). No text says that they carry one before they do.

## Addresses

| Address | Purpose |
| --- | --- |
| weavr.dev | Product pages, installation, releases |
| app.weavr.dev | Web client and the service that devices connect to |

The relay is a separate, closed service; only its protocol is described here.

## What a client may rely on

- After a service restart, clients reconnect without losing local work and do not act on old grants.
- A device that was removed cannot connect again until it is authorized again, whatever happens on the server's side (WR-TEST-12).
- If versions do not match, the client gets a clear error.
- The service measures connections, delivery delays, disconnects, approval waits and error kinds without recording content (WR-SEC-07).

[Documentation index](../README.md) · [Roadmap](14-roadmap.md) · [Open decisions](90-open-decisions.md)
