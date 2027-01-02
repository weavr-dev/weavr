# 13 · Modules

> Last updated: 2027-01-02 (v1.42) · Status: 🟡 Proposal; the module list becomes final as the first specs are approved · Concept → owner: [`01`](01-glossary.md)

This file holds three things: which module owns what, in which direction modules may depend on each other, and which spec comes in which step. The inside of a module is described in that module's specs, not here.

## Module map

| Module | Responsibility | Where does it run? | Account needed? |
| --- | --- | --- | --- |
| `session` | Workspace, tab, pane, session life cycle, virtual terminal, local service | Device | No |
| `adapter` | Provider adapters, adapter feature reports, tools offered to local agents | Device | No |
| `identity` | Account, login, device registration, device removal, keeping credentials; the keys of computers and which ones are known (🟡, ADR-0028) | Server and device | Yes |
| `team` | Team, invite, membership, team roles | Server | Yes |
| `policy` | Capability catalogue, grants, approval modes, team policy, decisions and decision records | Shared core; server and device run the same rule | Yes |
| `protocol` | Versioned message envelopes, field validation, error codes | Shared core | Yes |
| `relay` | The link, finding the connected device, routing envelopes, receipts | Server, and the link client on the device | Yes |
| `conversation` | Request life cycle, inbox, draft, running the intake and release gates, conversation history | Device; state information on the server | Yes |
| `remote` (🟡) | Reaching a terminal from a browser: turning it on, pairing browsers, the encrypted stream, what a browser may ask for (ADR-0025) | Device; the page is part of the closed service | Yes |
| `update` (🟡) | Looking for a newer release, checking it, putting its programs in place | Device | No |
| `count` (🟡) | The daily count: the question to its user, the answer, what is sent after a yes, and when (ADR-0024) | Device; sums at the closed service | No |

**Every module is a Rust package** (`51` WR-RS-02); allowed dependencies are enforced by the Cargo dependency list. The server sides of `identity`, `team` and `relay` are part of the closed service (ADR-0014). The relay is a separate, closed service; only its protocol is described here.

**Surfaces are not modules.** `cli`, `tui`, `web`, `mcp`, and later `desktop` and `mobile`, only call module commands and show the result. Each module spec defines its own commands and screens; the shared shell of a surface (navigation, responsive frame) comes with its own surface spec.

**Not modules yet.** Reading audit records, notifications and usage-limit reports are candidates once there is a need. Until then `policy` writes the decision record and `relay` the delivery record.

## Who owns a concept

1. **One owner, one writer.** Only the owner creates and changes a concept. Other modules ask for a change through the owner's command and get information through the owner's query.
2. **Owners are not made up.** If the criteria below do not decide, the owner is ❓ and goes to [`90`](90-open-decisions.md).

| # | Criterion | Example |
| --- | --- | --- |
| 1 | Who creates the concept and manages its life cycle? | The local service creates the session id → `session` |
| 2 | In which module is the concept's rule applied? | The duration of a grant → `policy` |
| 3 | Who receives the data from outside? | The provider's session information → `adapter` |
| 4 | Having many readers does not make an owner | Everybody lists sessions → still `session` |

**Pattern for a proposal:** "New concept: X · Proposed owner: Y · Reason: criterion … · Alternative: Z and why not." It is written in the spec as 🟡 and enters `01` when the spec is approved.

## How modules talk

A module reaches another one only through its published interface (WR-ARC-09). There are four shapes:

| Shape | Direction | Example name |
| --- | --- | --- |
| Query | The consumer asks, the owner answers | `Sessions.find` |
| Command | The consumer requests, the owner acts by its own rules | `Grants.revoke` |
| Event | The owner publishes, a listener reacts; the owner does not know the listener | `policy.grant.revoked` |
| Extension point | The owner defines the interface, the consumer implements and registers it | `EnvelopeHandler` |

Another module's internal type, store or rule is not used. An interface whose meaning changes gets a new name. An architecture test enforces this rule (WR-TEST-09).

## Allowed dependencies

A module knows another one (calls its queries or commands) only if this table says so. Listening to an event or implementing an extension point does not count as knowing. A row is added only if it creates no cycle.

| Module | Knows | Why? |
| --- | --- | --- |
| `protocol` | — | Pure types and validation |
| `session` | — | The local core depends on nothing (WR-ARC-03) |
| `identity` | — | Account and device stand on their own |
| `update` (🟡) | — | Knows files and public lists at two places (ADR-0023), no session and no account; the local service calls it |
| `count` (🟡) | — | Is given the version, the time and the names of mods; the local service calls it |
| `adapter` | `session` | Finds the agent in a session |
| `team` | `identity` | A member is an account |
| `policy` | `identity`, `team` | A decision needs account, device and membership |
| `relay` | `protocol`, `identity`, `policy` | Validates the envelope, knows who is connected, asks for a decision before delivery |
| `conversation` | `protocol`, `policy`, `session`, `adapter`, `relay`, `identity` (🟡) | Runs the request: checks the target session, applies the gates, gets the draft from the adapter, sends the answer. Has what people write locked and opened with the keys of `identity` (ADR-0028) |
| `remote` (🟡) | `protocol`, `identity`, `policy`, `session`, `adapter`, `relay`, `conversation` | Runs the stream of a browser: checks whose it is, asks for a decision, reads terminals and agents and passes on what is typed; hands the owner's decision on a question to the gates of `conversation` |

```mermaid
flowchart BT
  adapter --> session
  team --> identity
  policy --> identity
  policy --> team
  relay --> protocol
  relay --> identity
  relay --> policy
  conversation --> protocol
  conversation --> policy
  conversation --> session
  conversation --> adapter
  conversation --> relay
  conversation --> identity
  remote --> protocol
  remote --> identity
  remote --> policy
  remote --> session
  remote --> adapter
  remote --> relay
  remote --> conversation
```

`relay` hands an incoming envelope to `conversation` through an extension point; it does not know `conversation`. The same holds for a stream that a browser opens and `remote`. No module knows `remote`. `session` and `adapter` know none of the modules that need an account, so use without an account compiles and runs on its own.

## Designing a module boundary

A module spec starts with the boundary, before commands and screens:

| # | Step | Output |
| --- | --- | --- |
| 1 | Read the owner column in `01` and the dependency table above | Starting point |
| 2 | Write the slice's user flow step by step | List of steps |
| 3 | For each step, note what crosses the boundary: from whom to whom, what, in which shape | Boundary crossings |
| 4 | Look up the concepts involved in `01`; if missing, propose an owner | Concept differences |
| 5 | Every query and command must be an allowed dependency; otherwise turn it into an event or an extension point | Direction without cycles |
| 6 | Write provided and expected interfaces by name | List of interfaces |

## Spec map

Status: **draft** (written, waiting for the founder's approval), **waiting** (not written yet), **approved**, **implemented** (built under the founder's delegated approval; explicit approval still to come).

| Spec | Module | Slice | Step | Status |
| --- | --- | --- | --- | --- |
| [`session-1`](../specs/2026-12-21-session-1.md) | `session` | Local workspace and sessions (no account) | B1 | approved v1 |
| ~~`session-2`~~ | `session` | Session sharing: view and control | B6 | not written; `remote-2` covers it |
| [`session-3`](../specs/2026-12-21-session-3.md) | `session` | Using the terminal interface with the mouse | B1 | v1, implemented |
| [`session-4`](../specs/2026-12-22-session-4.md) | `session` | Workspaces on the left, tabs on top, menus, team and settings | — | v1, implemented |
| [`session-5`](../specs/2026-12-23-session-5.md) | `session` | Session description | — | v1, implemented |
| [`session-6`](../specs/2026-12-23-session-6.md) | `session` | A calmer screen | — | v1, implemented |
| [`session-7`](../specs/2026-12-23-session-7.md) | `session` | Pasting several lines, and the first start in the computer's language | — | v1, implemented |
| [`session-8`](../specs/2026-12-23-session-8.md) | `session` | Moving tabs and workspaces, and their order | — | v1, implemented |
| [`session-9`](../specs/2026-12-24-session-9.md) | `session` | Pinned terminals, in the desktop app | — | v1, implemented |
| [`session-10`](../specs/2026-12-24-session-10.md) | `session` | Tabs end with their terminals; closing one, and helpers below their starter | — | v3, implemented |
| [`session-11`](../specs/2026-12-27-session-11.md) | `session` | A pane and a tab at another place, and a tab that is pinned | — | v1 (🟡, the founder saw a draft and agreed, 2026-12-27; details under delegated approval), implemented |
| [`session-12`](../specs/2026-12-28-session-12.md) | `session` | A paste into Claude Code that can be read in the message | — | v1 (🟡, behaviour, limit and setting decided by the founder, 2026-12-28; details under delegated approval), implemented |
| [`session-13`](../specs/2026-12-29-session-13.md) | `session` | Weavr starts when its owner signs in to the computer | — | v1 (🟡, asked for by the founder, 2026-12-29; details under delegated approval), implemented |
| [`session-14`](../specs/2026-12-30-session-14.md) | `session` | Claude Code keeps its history in the terminal; the desktop app says where it does not | — | v1 (🟡, the label, the default and the note decided by the founder, 2026-12-30; details under delegated approval), implemented |
| [`session-15`](../specs/2026-12-31-session-15.md) | `session` | The history bar beside other agents | — | v1 (asked for by the founder, 2026-12-31; details under delegated approval), implemented |
| [`session-16`](../specs/2026-12-31-session-16.md) | `session`, `adapter` | An agent as a chat instead of a terminal, behind a switch under Experimental | — | v1 (approved by the founder, 2026-12-31; details 🟡), implemented |
| [`session-17`](../specs/2027-01-01-session-17.md) | `session` | The computer stays awake while an agent works | — | v1 (🟡, asked for by the founder, 2027-01-01; details under delegated approval), implemented |
| [`session-19`](../specs/2027-01-01-session-19.md) | `adapter`, `session` | What agents publish is kept and can be looked at | — | v1 (✅ approved by the founder, 2027-01-01; details 🟡), implemented |
| [`session-20`](../specs/2027-01-01-session-20.md) | `session` | An agent starts at a set time | — | v1 (✅ approved by the founder, 2027-01-01; details 🟡), implemented |
| [`session-21`](../specs/2027-01-01-session-21.md) | `session` | Terminals on a server over SSH | — | v1 (✅ approved by the founder, 2027-01-01; details 🟡), implemented |
| [`adapter-1`](../specs/2026-12-21-adapter-1.md) | `adapter` | Adapter contract, feature report, local tools | B2 | v1, implemented |
| [`adapter-2`](../specs/2026-12-22-adapter-2.md) | `adapter` | Agent stage read from the screen | — | v1, implemented |
| [`adapter-3`](../specs/2026-12-22-adapter-3.md) | `adapter` | A skill that teaches agents to use Weavr | — | v1, implemented |
| [`adapter-4`](../specs/2026-12-23-adapter-4.md) | `adapter` | When an agent is free, and what a question waits for | — | v1, implemented |
| [`adapter-5`](../specs/2026-12-23-adapter-5.md) | `adapter` | An agent that asks its owner has not finished | — | v5, implemented |
| [`adapter-6`](../specs/2026-12-23-adapter-6.md) | `adapter` | More tools, and tools that run as scripts | — | v1, implemented |
| [`adapter-7`](../specs/2026-12-23-adapter-7.md) | `adapter` | One place for each tool | — | v1, implemented |
| [`adapter-8`](../specs/2026-12-23-adapter-8.md) | `adapter` | Agents that start agents | — | v2, implemented |
| [`adapter-9`](../specs/2026-12-24-adapter-9.md) | `adapter` | Programs that say themselves what they do | — | v2, implemented |
| [`adapter-10`](../specs/2026-12-24-adapter-10.md) | `adapter` | Any tool can be started, from its template | — | v1, implemented |
| [`adapter-11`](../specs/2026-12-24-adapter-11.md) | `adapter` | Looking into an agent's background work | — | v2, implemented |
| [`adapter-12`](../specs/2026-12-24-adapter-12.md) | `adapter` | Offering the skill | — | v1, implemented |
| [`adapter-13`](../specs/2026-12-24-adapter-13.md) | `adapter` | Agents and shells go on by themselves after a restart, in every workspace | — | v3, implemented |
| [`adapter-14`](../specs/2026-12-31-adapter-14.md) | `adapter` (touches `conversation`) | Codex and a later OpenCode are followed as the others are | — | v1 (🟡, asked for by the founder 2026-12-31), implemented |
| [`adapter-15`](../specs/2026-12-31-adapter-15.md) | `adapter` | More agents to start, and only those that are installed, the most used first | — | v1 (approved by the founder, 2026-12-31), implemented |
| [`adapter-16`](../specs/2026-12-31-adapter-16.md) | `adapter` | How much of the accounts of the agents is used | — | v1 (approved by the founder, 2026-12-31; details 🟡), implemented |
| [`adapter-17`](../specs/2027-01-01-adapter-17.md) | `adapter` | More agents as a chat: Antigravity, OpenCode and Codex | — | v1 (🟡, asked for by the founder, 2027-01-01), implemented |
| [`adapter-18`](../specs/2027-01-01-adapter-18.md) | `adapter` | They go on with their conversation after a restart, too | — | v1 (🟡, asked for by the founder, 2027-01-01; details under delegated approval), implemented |
| [`identity-1`](../specs/2026-12-21-identity-1.md) | `identity` | Account, login, device registration and removal | B3 | v1, B3 part implemented |
| [`identity-2`](../specs/2026-12-26-identity-2.md) | `identity`, `conversation` | Changing the user: the earlier account stays until the other one is confirmed | B3 | v1 (2026-12-26, asked for by the founder); details under delegated approval |
| [`identity-3`](../specs/2026-12-26-identity-3.md) | `identity`, `policy`, `conversation`, `remote` | Accounts that stay on this computer, and switching between them without a login | B3 | v1 (2026-12-26, asked for by the founder); details under delegated approval |
| [`protocol-1`](../specs/2026-12-21-protocol-1.md) | `protocol` | Envelope, version, error codes | B3, B4 | v1, B3 part implemented |
| `relay` slices | `relay` | Link, routing, delivery; then the status feed of shared sessions and resolving an alias to a session id (OQ-18) | B3, B4 | not published (closed service) |
| `web-1` | surface | Web shell: navigation, responsive frame, the browser client's identity and transport (OQ-02, OQ-21) | B3 | not published (closed client) |
| [`team-1`](../specs/2026-12-21-team-1.md) | `team` | Team, invite, membership, roles | B4 | v1, implemented |
| [`policy-1`](../specs/2026-12-21-policy-1.md) | `policy` | Capability catalogue, grants, approval system; discover, status and ask | B4 | v1, implemented |
| [`policy-2`](../specs/2026-12-22-policy-2.md) | `policy` | Scope and duration of sharing, automatic acceptance | B4 | v1, implemented |
| [`policy-3`](../specs/2026-12-24-policy-3.md) | `policy` | What the owner approves (ADR-0018) | B4 | v1, implemented |
| [`conversation-1`](../specs/2026-12-21-conversation-1.md) | `conversation` | Question and answer: request, inbox, draft, approval | B4 | v1, implemented |
| [`conversation-2`](../specs/2026-12-22-conversation-2.md) | `conversation` | The question is asked on top of the screen | B4 | v1, implemented |
| [`conversation-3`](../specs/2026-12-22-conversation-3.md) | `conversation` | The question goes to the open agent | B4 | v1, implemented |
| [`conversation-4`](../specs/2026-12-25-conversation-4.md) | `conversation` | People of a team write to each other, and a word such as `/review` reaches an agent | B4 | ✅ v1 (2026-12-25, founder), v1.1 (🟡, a message waits until its reader's computer has it), v1.2 (🟡, one's own message calls one's own command); details under delegated approval |
| [`conversation-5`](../specs/2026-12-26-conversation-5.md) | `conversation` | While writing to the team: names, commands and emojis to pick from, and messages that are easier to read | B4 | v1 (🟡, asked for by the founder 2026-12-26), v1.1 (🟡, one's own commands in the list, too); details under delegated approval |
| [`conversation-6`](../specs/2026-12-26-conversation-6.md) | `conversation`, `policy`, `remote` | The owner answers a teammate's question from their own phone or browser | B4 | ✅ v1 (2026-12-26, founder), not implemented yet |
| [`conversation-7`](../specs/2026-12-28-conversation-7.md) | `conversation` | Naming a pull request or an issue with `#` while writing to the team | B4 | v1 (🟡, asked for by the founder 2026-12-28); details under delegated approval |
| [`conversation-8`](../specs/2026-12-28-conversation-8.md) | `conversation` | Writing to everyone with `@all`, and commands that run by themselves | B4 | v1 (🟡, asked for by the founder 2026-12-28); details under delegated approval |
| [`conversation-9`](../specs/2026-12-29-conversation-9.md) | `conversation` | The messages of the team on one's own phone, through one's own computer | B8 | v1 (🟡, asked for by the founder 2026-12-28); details under delegated approval |
| [`conversation-10`](../specs/2026-12-29-conversation-10.md) | `conversation` (with `identity`) | What teammates write to each other is encrypted between their computers (ADR-0028) | B4 | v2 (goal decided by the founder, 2026-12-29; details under delegated approval), not implemented yet |
| [`conversation-11`](../specs/2026-12-30-conversation-11.md) | `conversation` | Giving a command to the team as a message (ADR-0030) | B4 | v2 (the way decided by the founder, 2026-12-30; details 🟡), not implemented yet |
| [`conversation-12`](../specs/2026-12-30-conversation-12.md) | `conversation` (with `relay`) | A message reaches whoever is away, and a sign says how far it came (ADR-0031) | B4 | v1 (goal decided by the founder, 2026-12-30; details 🟡), the signs are built, the rest in parts |
| [`remote-1`](../specs/2026-12-22-remote-1.md) | `remote` (🟡 new) | Reaching your own computer from a browser | B6, own devices only | draft v1 |
| [`remote-2`](../specs/2026-12-24-remote-2.md) | `remote` (🟡 new), `policy` | A teammate watches a terminal, or types in it | B6 | ✅ v3 (2026-12-25, founder), v8 (🟡); watching opens with a risk that is accepted and without an independent review ([`60`](60-security.md); ✅ 2026-12-29, founder), typing stays closed (✅ 2026-12-26, founder) |
| [`remote-3`](../specs/2026-12-26-remote-3.md) | `remote` (🟡 new), `protocol` | The owner's browser lists helpers and background work, looks into one piece, and shows the icon of an agent's program | B6, own devices only | ✅ v1 (2026-12-26, founder), v1.1 (🟡, the icons; details under delegated approval), implemented |
| [`remote-4`](../specs/2026-12-26-remote-4.md) | `remote` (🟡 new) | Pairing a browser with a picture (QR code) of the code, and copying the code | B6, own devices only | ✅ v1 (2026-12-26, founder), details under delegated approval |
| [`remote-5`](../specs/2026-12-28-remote-5.md) | `remote` (🟡 new), `protocol` | The owner's list of computers says where remote access is off, and does not offer to open it | B6, own devices only | v1 (🟡, asked for by the founder 2026-12-28; details under delegated approval), implemented |
| [`remote-6`](../specs/2027-01-01-remote-6.md) | `remote` (🟡 new) | Straight to your computer in the same network | B6, own devices only | v1 (✅ approved by the founder, 2027-01-01; details 🟡), built and not offered before the review of its D-4 |
| [`update-1`](../specs/2026-12-23-update-1.md) | `update` (🟡 new) | Automatic updates | B4 | v1, implemented |
| [`update-2`](../specs/2026-12-24-update-2.md) | `update` | One button for updates, and version numbers that rise | — | v1, implemented |
| [`update-3`](../specs/2026-12-26-update-3.md) | `update` | An update needs the same SHA-256 at weavr.dev and at GitHub (ADR-0023) | — | v1 (goal decided by the founder, 2026-12-26; details under delegated approval), implemented |
| [`update-4`](../specs/2026-12-27-update-4.md) | `update` | The desktop app on a Mac: its build, its place and its installer | — | v1, implemented (goal decided by the founder, 2026-12-27; details under delegated approval) |
| [`count-1`](../specs/2026-12-26-count-1.md) | `count` (🟡 new) | The daily count: after a yes, version, system and mods of the gallery, without an identifier (ADR-0024) | — | draft v1; goal and content decided by the founder (2026-12-26) |
| [`mods-1`](../specs/2026-12-25-mods-1.md) | surface: desktop app | Mods and designs: what they are, what they may do, how one is brought in (ADR-0019) | — | ✅ v1 (2026-12-25, founder), implemented |
| [`mods-2`](../specs/2026-12-26-mods-2.md) | surface: desktop app | A gallery that anybody fills, a page for each entry, updates | — | v1.1 (asked for by the founder, 2026-12-26; details under delegated approval), implemented |
| [`mods-3`](../specs/2026-12-26-mods-3.md) | surface: desktop app | What a mod does without being seen first: lines for agents, and starting one | — | v1 (goal decided by the founder, 2026-12-26; details under delegated approval) |
| [`mods-4`](../specs/2026-12-28-mods-4.md) | surface: desktop app | A mod works on GitHub with the login that is meant, and has a menu on a part of its panel | — | v1 (goal decided by the founder, 2026-12-28; details under delegated approval), implemented |
| [`mods-5`](../specs/2026-12-29-mods-5.md) | surface: desktop app | Parts for forms in a mod: several of a list, rows that say more, and another order by dragging | — | v1 (asked for by the founder, 2026-12-29; details under delegated approval), implemented |
| [`arrange-1`](../specs/2026-12-26-arrange-1.md) | surface: desktop app, web client | The column that shrinks to a strip and widens when somebody points at it; mods in it | — | v1 (goal decided by the founder, 2026-12-26; details under delegated approval) |
| [`arrange-2`](../specs/2026-12-27-arrange-2.md) | surface: desktop app | A tab or a pane is taken to another place, by mouse, by keyboard or from a menu | — | v1 (🟡, the founder saw a draft and agreed, 2026-12-27; details under delegated approval), implemented |
| [`arrange-3`](../specs/2026-12-27-arrange-3.md) | surface: desktop app | How a pinned tab looks, and pinning by moving | — | v1 (🟡, the founder saw a draft and agreed, 2026-12-27; details under delegated approval), implemented. Still open, as the spec says: two names that begin the same have the same letters, and the web client does not tell a pinned tab apart |
| [`arrange-4`](../specs/2026-12-27-arrange-4.md) | surface: desktop app | The list, the team's messages and panels of mods stand at the left, the right or the bottom, open or small | — | v1 (🟡, the founder saw a draft and agreed, 2026-12-27; details under delegated approval), implemented in part: the list and the messages at the left or right, panels at all three sides, small parts and looking at them, moving, designs and "as usual" with "Undo". Not yet: the list and the messages at the bottom, one pane at a time in a narrow window |
| [`arrange-5`](../specs/2026-12-27-arrange-5.md) | surface: desktop app | The list shows agents only, on one line each if its owner wants, and background work of an agent in one row | — | v1, implemented (goal decided by the founder, 2026-12-27; details under delegated approval) |
| [`arrange-6`](../specs/2026-12-28-arrange-6.md) | surface: desktop app | What is looked at stands beside its strip, a line without buttons, and a page of its own for each mod | — | v1, implemented (goal decided by the founder, 2026-12-28; details under delegated approval) |
| [`arrange-7`](../specs/2026-12-29-arrange-7.md) | surface: desktop app | What the agents do is seen on the icon in the taskbar and the Dock; a way back to the newest line; a field of a mod that shows a long text | — | v1 (asked for by the founder, 2026-12-29; details under delegated approval; ADR-0027), implemented |
| [`arrange-8`](../specs/2026-12-31-arrange-8.md) | surface: desktop app | The settings stand where the terminals are | — | v1 (approved by the founder, 2026-12-31; details 🟡), implemented |
| [`marks-1`](../specs/2026-12-28-marks-1.md) | surface: desktop app | Marks beside a terminal: signs in a margin for pinned lines and prompts, and a light on the line one goes to | — | v2 (🟡, asked for by the founder, 2026-12-28; details under delegated approval), implemented |
| [`mobile-1`](../specs/2026-12-28-mobile-1.md) | surface: mobile app | What waits for a person, their computers and the terminals shared with them, on a phone | B8, a first part ahead of the order | v1 (🟡), implemented; its login and its way to a computer are replaced by `mobile-2` |
| [`mobile-2`](../specs/2026-12-28-mobile-2.md) | surface: mobile app, `identity`, `remote` (🟡 new) | A phone opens the terminals of its person's computers itself; a login that returns into the app, several accounts, pairing by the camera | B8, own devices only | v1 (goal, direct connection and kinds of packages decided by the founder, 2026-12-28; details under delegated approval), not implemented yet |
| [`notify-1`](../specs/2026-12-28-notify-1.md) | `session`, `relay`, surface: mobile app | A phone hears that an agent has finished or waits | B8 | v1 (goal decided by the founder, 2026-12-28; details under delegated approval) |
| number to be given | `policy`, `conversation`, `adapter`, `protocol` | The task capability: scope limits and approval; accepting, executing and approving work; execution with write access; work envelopes | B5 | waiting |

The task slices were first planned as `policy-2`, `conversation-2`, `adapter-2` and `protocol-2`; the first three numbers now belong to the specs above.

Cross-cutting document: [two-device acceptance tests](../specs/2026-12-21-two-device-acceptance.md) (the acceptance condition of B4).

[Documentation index](../README.md) · [Roadmap](14-roadmap.md)
