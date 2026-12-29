# 11 · Platforms and distribution

> Last updated: 2026-12-28 (v1.7) · Related: ADR-0001, ADR-0002, ADR-0014, ADR-0017, ADR-0021, ADR-0023, ADR-0024

## Surfaces and their order (✅ WR-PRD-05)

| Order | Surface | Account needed? | What does it offer? | Step |
| --- | --- | --- | --- | --- |
| 1 | CLI and TUI | No | All of local session management; team and sharing commands after login | From B1 |
| 1 | MCP | No | Weavr tools for local agents | From B2 |
| 1 | Web | Yes (OQ-02, closed) | Account, devices, team, inbox, approval and sharing; later view and control | From B3 |
| 2 | Desktop (Windows, Linux, macOS) | No | What the CLI and web do, in one application with a better experience. Windows comes first (ADR-0014) | B7 |
| 3 | Mobile (iOS, Android) | Yes | What waits for its person, their computers, and the terminals on those, in the app itself (✅ 2026-12-28, decided by: founder; the order of its parts is 🟡); then notifications, inbox, approval | B8 |

Technology: CLI with Clap, TUI with Ratatui, desktop with GPUI, mobile with Flutter (ADR-0006); web client with TypeScript, React and xterm.js (OQ-25, closed).

Rules:

1. **Surface order is not feature order.** A new capability is delivered in the CLI and web first. Desktop and mobile carry proven behaviour and add no rules (WR-ARC-02).
2. **The web is responsive from day one.** Until the mobile app exists, a phone's browser is fully usable for the inbox; approval can be given from the phone if remote approval is on at the target device (WR-UI-06).
3. **The core is tested without a surface.** Desktop and mobile get their own releases only once the core contract is stable.
4. **Operating systems.** Windows is verified first (🟡, OQ-14). Other platforms are announced on the basis of test results; an unverified platform is not listed as supported.
5. **The desktop app is made for Windows and macOS together** (✅ 2026-12-27, decided by: founder): new work on it is done and tested for both. Until people have used it on real Macs, of both kinds, the app on macOS is called a preview (🟡).

## Ways of running

| Model | For whom? | What does it take? |
| --- | --- | --- |
| **Local** | Users without an account | Only the installation. No connection to the relay; the daily count goes to the same address, app.weavr.dev, and only after a yes (ADR-0024). Model providers keep their own connection needs |
| ~~**On your own server**~~ | ~~A team that runs its own server~~ | **Not offered. Superseded by ADR-0014** (✅ 2026-12-22, decided by: founder): the relay and the web client are closed source |
| **Weavr service** | Users with an account, and teams | The user installs the program and logs in. Weavr runs the service. Pricing is open |

## Installation and updates

- CLI and core are installed together; App and core are installed together (ADR-0014).
- The program checks weavr.dev for a newer release, verifies the download against its SHA-256 and installs it. An update never ends a running service or its sessions by itself, and updating can be turned off (ADR-0017).
- An update is installed only if the release at GitHub names the same SHA-256 for that version and system (✅ 2026-12-26, decided by: founder, ADR-0023). Every version that weavr.dev offers therefore needs a release with its own number at GitHub, and the addresses there do not change. Where GitHub is blocked, a new version is installed by hand.
- The files for Windows are not signed for now, so Windows may warn about an unknown publisher. The builds that people get carry an attestation: whoever checks it learns which workflow built the file, and from which commit (✅ 2026-12-26, decided by: founder, ADR-0021). Those of `weavr` carry one since 1.0.38, those of the desktop app from the release after 1.0.12 on. One that could not be attested does not come out.
- **Every release stays** (✅ 2026-12-26, decided by: founder). A merge into `main` that changes the program or its installers makes a release at GitHub with a number of its own, `v1.0.N`, with notes, `SHA256SUMS` and `manifest.json`. It comes out whole, and its builds are never replaced. The build for Apple silicon is added later; a version that was soon followed by the next can be without it. The same holds for the builds of the desktop app for Macs. The releases of the desktop app, `app-1.0.N` in its own repository, stay as well. 🟡 A release is not deleted while weavr.dev offers its version.
- On a Mac the app is installed with one command, like the core. Nothing for Macs has a signature by Apple (🟡, `update-4`): what a browser downloads does not open there, what the command fetches does.
- weavr.dev takes its versions from these releases, and only from one that is whole. The rolling pre-release `edge` holds the same files; it changes only after the release with the number is out. The tests of the installers and the workflow that adds the build for Apple silicon read it.

## Addresses

| Address | Purpose |
| --- | --- |
| weavr.dev | Product pages, installation, releases, the gallery. Only files: it takes nothing |
| app.weavr.dev | Web client and the service that devices connect to; on a path of its own it takes the daily count of those who said yes, also without an account (🟡, ADR-0024) |

The relay is a separate, closed service; only its protocol is described here.

## What a client may rely on

- After a service restart, clients reconnect without losing local work and do not act on old grants.
- A device that was removed cannot connect again until it is authorized again, whatever happens on the server's side (WR-TEST-12).
- If versions do not match, the client gets a clear error.
- The daily count comes only from computers whose user said yes. Only sums by day are kept of it. The network address is not written down with a message, and neither a message nor a sum is brought together with an account, its computers or their links (🟡, ADR-0024).
- The service measures connections, delivery delays, disconnects, approval waits and error kinds without recording content (WR-SEC-07).

[Documentation index](../README.md) · [Roadmap](14-roadmap.md) · [Open decisions](90-open-decisions.md)
