# 14 · Roadmap

> Last updated: 2026-12-29 (v1.5) · Order: 🟡 Proposal (platform order ✅ WR-PRD-05) · Spec map: [`13`](13-modules.md)

There is no fixed schedule or team size, so steps depend on delivery conditions, not dates. Each step leaves a product that is usable on its own; the next one does not break it. The flow is the same in every step: approved spec → approved plan → TDD → PR ([`02`](02-working-guide.md)).

## Steps

| Step | What is delivered? | Surface | Account | Acceptance condition |
| --- | --- | --- | --- | --- |
| **B0 · Foundation** | Knowledge base, module map, standards, first spec drafts | — | — | The founder approved the knowledge base and the spec map; OQ-01 was decided |
| **B1 · Local core** | Workspace, tab, pane, session; detach and reattach; ending a process | CLI, TUI | None | Session ids do not change when the interface closes and opens again. Turkish text and large output pass their tests on Windows. No command asks for a login |
| **B2 · Agents** | Adapter contract, the first two provider candidates, tools for local agents | CLI, TUI, MCP | None | A question and an answer between two different providers on one device are shown end to end. The interface explains an unsupported adapter feature |
| **B3 · Account and link** | Login, device registration and removal, link to the relay, web shell and device list | CLI, TUI, web | Optional | T01 and T12 pass. A server restart loses no local terminal. For a user who does not log in, B1 and B2 behave as before |
| **B4 · Team and permitted questions** | Team, invite, membership; discover, status and ask; inbox, draft, approval | CLI, TUI, web, MCP | Required | [T01–T12](../specs/2026-12-21-two-device-acceptance.md) pass on two real devices. Data separation between two teams and removal from a team are tested |
| **B5 · Giving work** | The task capability: scope, acceptance, execution, approval of the result | CLI, web, MCP | Required | An ask grant cannot start work. No tool runs before the owner accepts. No result leaves without approval |
| **B6 · Session sharing** | View and control: a teammate watches a shared terminal, or types in it; remote access to your own device | CLI, TUI, desktop, web | Required | The encryption decision (OQ-07) is closed. Sharing is always visible on the owner's screen and ends with one action; for the owner's own browser, ADR-0016 replaces this. Before sharing with a teammate opens to everyone, the independent review of WR-SEC-13 is done (✅ 2026-12-25, decided by: founder). Watching opens before it, with a risk that is accepted ([`60`](60-security.md)); typing waits for it (✅ 2026-12-29, decided by: founder) |
| **B7 · Desktop** | Windows, Linux and macOS application | Desktop | Optional | The desktop app passes the same permission matrix test as the CLI and web |
| **B8 · Mobile** | iOS and Android application; notifications, inbox, approval | Mobile | Required | Notifications show no private content by default. On a small screen it is clear on whose behalf and for which session approval is given |
| **Stable release** | Installation documents, version compatibility table | All | — | Installation on a clean machine and version upgrades pass their tests. ~~Hosting your own server; no mandatory dependency on the managed service (WR-PRD-09)~~: superseded by ADR-0014 |

The founder asked for the desktop app on Windows ahead of this order on 2026-12-22 (ADR-0014). The acceptance condition of B7 does not change.

The web starts with its shell in B3 and grows with the screens of each step. A step is not finished until its behaviour is delivered in the CLI and, where it applies, on the web together (vertical slice, `02` rule 30).

## Versions

- **Versions do not follow the steps (🟡).** They begin at 1.0.1, and every release has a number higher than the one before, and than every tag with a number: one that was given out is not used again, also if its release was taken back. The number says which release it is, not which step is finished. The command line and the desktop app count separately. Details: [`update-2`](../specs/2026-12-24-update-2.md).
- What a step has to pass is its acceptance condition above. The full two-device matrix T01–T12 is the condition of B4; B3 needs only T01 and T12.
- The licence is open from the start (ADR-0003). "Open source release" is not a step of its own; the stable release is the threshold for stability and ease of installation.
- An unverified ability is not advertised: remote control, automatic answers, a mobile client or end-to-end encryption are not described as existing until the acceptance condition of their step has passed.

## K0 · Exploration

Exploration tests the riskiest assumptions before the steps begin. Its code is throwaway and does not enter `main` ([`02`](02-working-guide.md) → Exploration code). Results go to `docs/notes/` with version, operating system and observation.

| Order | Assumption tested | Who uses the result | Evidence |
| --- | --- | --- | --- |
| P1 | With a real provider, a live session can be found and an answer matched to its question; two sessions with the same name do not get mixed up | `adapter-1`, B2 | Adapter feature table, local evidence for T02 |
| P4 | Two devices can connect from different networks without opening a port or setting up a VPN | `relay`, B3 | Evidence for T01 |
| P7 | The Windows virtual terminal is stable with Turkish characters, resizing, long output and the cancel key | `session-1`, B1 | Experiment note; the Windows tests of the first PR cover it |

Other work that an earlier plan listed as proof-of-concept is now TDD work inside the steps:

| Earlier item | Now in |
| --- | --- |
| P2 · Requests without a grant or with an expired one are refused (T03, T04, T08, T10) | B4, `policy` |
| P3 · A repeated message is not processed twice (T06, T07) | B3 and B4, `relay` and `conversation` |
| P5 · An unapproved draft does not leave the device (T02, T05, T09, T11) | B4, `conversation` |
| P6 · The whole flow is rebuilt from a clean installation | Acceptance of B4 |

## Left until after the first stable release

Group questions, multi-agent review, shared project memory and unsupervised automatic answers are separate product decisions. The first pilot measures how many requests reach the right target, are declined, or stop because context was missing; priorities follow from that.

[Documentation index](../README.md) · [Platforms and distribution](11-platforms-and-distribution.md)
