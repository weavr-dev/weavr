# 01 · Glossary

> Last updated: 2027-01-02 (v1.28) · Status: 🟡 Proposal; ownership becomes final as the first specs are approved · How the owning module is chosen: [`13`](13-modules.md)

Code, file, message-field and command names are in English, and so are the documents (ADR-0015). Look here before you introduce a new name. A concept that is not in these tables is written in its spec as a 🟡 proposal and moves here when the spec is approved.

## Local work

| Term | Code name | Meaning | Owning module |
| --- | --- | --- | --- |
| Workspace | `workspace` | A project folder, its tabs and its view settings | `session` |
| Tab | `tab` | Panes used together for one job | `session` |
| Pane | `pane` | The part of the screen that shows a terminal | `session` |
| Session | `session` | A running process followed by the local service, and its unique id. The id belongs to the process; a session reopened under the same name gets a new id | `session` |
| Alias | `alias` | The name an owner gives a session (`frontend`). It does not have to be unique | `session` |
| Starter | `started_by` | The session from inside which another one was started; that one is its helper (🟡) | `session` |
| Home | `home` | The workspace that lists a session, where that is not the one of its folder. It says where a row stands; a share follows the folder (🟡) | `session` |
| Pin | `pin` | A terminal that its owner keeps at the top of the list (🟡) | `session` |
| Pinned tab | `pinned` | A tab that stands before the others of its workspace and is not closed by mistake. Not a `pin`: that is about a terminal in the list (🟡) | `session` |
| Local service | `daemon` | The process that runs under the user's account on the device and owns the sessions | `session` |
| Start at sign-in | `at_sign_in` | The system starts the local service, or the app and with it the service, when the owner signs in to the computer. Not the login of an account (🟡) | `session` |
| History bar | `history_bar` | The bar at the right of a terminal, on which what went by, one's own prompts and the pinned lines stand. As a setting: whether Claude Code draws so that the terminal keeps this history (🟡) | `session` (the setting), surface: desktop app (the bar) |
| Chat view | `chat` | A session whose agent speaks through pipes and has no terminal, with the same conversation. A terminal becomes one and the other way around by a switch, CLI and GUI. Not a `conversation`: that is between a sender and a target (🟡) | `session` (the process), `adapter` (how a tool speaks) |
| Keeping awake | `awake` | The local service asks the system not to go to sleep by itself while an agent works (🟡) | `session` |
| Artifact | `artifact` | A page or document that an agent published, and the copy of it that Weavr keeps on this computer (🟡) | `session` |
| Scheduled work | `job` | What an agent is started with, where, and on which days at what time (🟡) | `session` |
| Server | `host` | A computer that the person reaches with their own `ssh`; what runs in the Weavr there is listed here, on the phone and in the browser (🟡) | `session` |
| Agent | `agent` | A supported AI tool running in a session | `adapter` |
| Background work | `background` | A command, a monitor or a sub-agent that an agent's tool runs inside the agent's own terminal. Not a helper: that is a session of its own (🟡) | `adapter` |
| Provider | `provider` | The tool that supplies the agent (for example a coding CLI) | `adapter` |
| Adapter | `adapter` | The component that exchanges questions, work and answers with one provider | `adapter` |
| Adapter feature | `adapter_feature` | Something the adapter reports it can do with that provider (find a session, run read-only, and so on) | `adapter` |
| Usage limit | `usage_limit` | How much of an account's allowance with a provider is used, and when it begins anew, as the tool's own program says it (🟡) | `adapter` |

## Account and team

| Term | Code name | Meaning | Owning module |
| --- | --- | --- | --- |
| Account | `account` | The identity of a logged-in user | `identity` |
| Active account | `active_account` | The account in use on this computer; at most one (🟡) | `identity` |
| Kept account | `kept_account` | An account that is logged in on this computer and not in use. Nothing of it is in force until its owner switches to it (🟡) | `identity` |
| Device | `device` | A computer registered to an account that runs the local service | `identity` |
| Device registration | `device_registration` | Adding a device to an account and giving it a credential | `identity` |
| Team key | `team_key` | The key of one computer for one account, with which it locks and opens what teammates send each other. Not the key for browsers (🟡) | `identity` |
| Known computers | `known_computers` | The list, on a computer, of people's computers and their keys, and how each became known (🟡) | `identity` |
| Introduction | `introduction` | The word of a known computer that another one belongs to the same account, or no longer does (🟡) | `identity` |
| Team | `team` | A group of accounts that can grant each other access | `team` |
| Membership | `membership` | An account's place and role in a team | `team` |
| Invite | `invite` | A time-limited, single-use record that calls an account to a team | `team` |
| Team role | `team_role` | The right to manage the team: `owner`, `admin`, `member`. It gives no access to sessions | `team` |

## Authorization

| Term | Code name | Meaning | Owning module |
| --- | --- | --- | --- |
| Capability | `capability` | A kind of thing the other side may do in a session: `discover`, `status`, `ask`, `task`, `view`, `control` | `policy` |
| Grant | `grant` | Permission an owner gives to a specific person, for a specific session, with specific capabilities and an end time | `policy` |
| Approval mode | `approval_mode` | Which gates of a capability need a person's approval: `manual`, `manual-both`, `auto-intake`, `auto` (ADR-0018) | `policy` |
| Intake gate | `intake_gate` | The point where an incoming request is accepted | `policy` (the rule), `conversation` (running it) |
| Release gate | `release_gate` | The point where content about to leave the device is approved | `policy` (the rule), `conversation` (running it) |
| Team policy | `team_policy` | The ceiling a team admin puts on the grants that can be given in the team | `policy` |
| Decision | `decision` | The result of a request at one checkpoint: allow or deny, with a reason code | `policy` |
| Relation | `relation` | Where the requester stands relative to the target device: `self` (the owner's own other device) or `teammate` | `policy` |

## Messaging

| Term | Code name | Meaning | Owning module |
| --- | --- | --- | --- |
| Envelope | `envelope` | A versioned message carried between devices | `protocol` |
| Sealed message | `sealed` | An envelope whose content only the computers it is meant for can open, and that shows them which computer made it (🟡) | `protocol` |
| Request | `request` | A message sent to use a capability (a question or work) | `conversation` |
| Conversation | `conversation` | The series of requests and answers between a sender and a target | `conversation` |
| Inbox | `inbox` | The list of requests waiting on the target device. It never mixes with the terminal being typed in | `conversation` |
| Draft | `draft` | An answer the agent produced that is not approved yet. It never goes to another account. It is shown on the owner's own other client only when remote approval is on | `conversation` |
| Remote approval | `remote_approval` | Lets the owner see the inbox and the draft, and approve, from their own other device or a browser. It is turned on at the device and is off by default (🟡) | `policy` (the rule), `conversation` (running it) |
| Answer source | `answer_source` | How the answer was produced: `live_session` (the live session's context) or `selected_summary` (a summary the owner chose) | `conversation` |
| Relay | `relay` | The service that devices connect out to and that carries envelopes. Its server side is closed source (ADR-0014) | `relay` |
| Link | `link` | The open two-way channel between a device and the relay | `relay` |
| Notice | `notice` | One word of a computer to the phones of its own account: an agent has finished, or waits for its owner. It names no terminal and holds no text (🟡) | `relay` |
| Receipt | `receipt` | A message saying that an envelope was received: by the relay, or by the reader's own computer (🟡) | `relay` |
| Held message | `held` | A locked message, or a note about one, that the relay keeps for one computer until that computer is done with it, or for three days (ADR-0031, 🟡) | `relay` |
| Message | `talk` | What one person wrote to people of a team. Not a `request`: it asks no agent and has no answer of its own (🟡) | `conversation` |
| Sign | `sign` | How far one's own message came: still here, at the server, at everybody's computer, read by everybody, late, given up (🟡) | `conversation` |
| Read note | `read` | The word of a reader's computer to that of the writer that a message was read, inside the lock (🟡) | `conversation` |
| Room | `room` | Where messages stand together: the whole team, or two people (🟡) | `conversation` |
| Team command | `team_command` | A word such as `/review` that its owner tied to a skill file and a terminal, on their own computer. Teammates see at most its name, unless its owner gives it to them (🟡) | `conversation` |
| Offer | `offer` | The instructions of a team command as their maker gave them to a team. It does nothing until its reader has read it and turned it on (ADR-0030, 🟡) | `conversation` |
| Maker | `maker` | Whoever gave a command to the team. Only they change it (🟡) | `conversation` |

## Remote access

| Term | Code name | Meaning | Owning module |
| --- | --- | --- | --- |
| Remote access | `remote_access` | The setting on a computer that lets its owner's paired browsers reach its terminals. It is off by default. Not `remote_approval`, which is about questions and drafts (🟡) | `remote` |
| Paired browser | `paired_browser` | A browser whose key the computer knows, with its name and last use. It is not a `device` (🟡) | `remote` |
| Pairing code | `pair_code` | A code that introduces a browser to a computer, once (🟡) | `remote` |
| Remote stream | `remote_stream` | The encrypted channel between one tab of a browser and one computer (🟡) | `remote` |

## Updates

| Term | Code name | Meaning | Owning module |
| --- | --- | --- | --- |
| Release | `release` | A published version with a number of its own. It holds one build for each system, and it stays (🟡) | `update` |
| Build | `build` | The programs of one version for one system, as one archive (🟡) | `update` |
| Attestation | `attestation` | A statement, signed by GitHub, of which workflow built a file. Not a signature of the program (🟡) | `update` |
| Update | `update` | Putting the programs of a newer release in place of the installed ones (🟡) | `update` |

## Parts of a window

A surface concept: the desktop app and the web client know it (🟡).

| Term | Code name | Meaning |
| --- | --- | --- |
| Column | `column` | The list of terminals, with the ways to everything else. At the left at first; in the desktop app its owner can put it at the right, and it has only terminals with an agent until they choose otherwise (🟡) |
| Group of background work | `group_work` | One row of the column for all the background work of one agent, once it is more than a chosen number of pieces. Desktop app only (🟡) |
| Side part | `side_part` | What can stand beside the terminals: the column, the team's messages, a panel of a mod. Each can stand at the left, the right or the bottom, open or small. Desktop app only (🟡) |
| Strip | `strip` | What stays of a side while something at it is small. The column is there with the same rows without their words, another side part with a sign. The parts that are small at one side share one strip (🟡) |
| Landing | `drop_place` | The place that a tab, a pane or a side part would take if it were put down now, or why it cannot. Nothing has moved yet. Desktop app only (🟡) |
| Mark | `marks` | A sign on the bar at the right of a terminal that leads to a row of it: a prompt, a line its owner pinned, or a place text was copied from. Only in the app and only while the terminal is open there. A pinned line is not a `pin`: that is a terminal in the list. Desktop app only (🟡) |

## Counting

| Term | Code name | Meaning | Owning module |
| --- | --- | --- | --- |
| Daily count | `count` | Once a day a computer whose user said yes says which version of Weavr it has, for which system, and which mods of the gallery are on. No identifier (ADR-0024). Not a measurement of what somebody does (🟡) | `count` (🟡) |

## Mods and designs

A surface concept: only the desktop app knows them (ADR-0019, 🟡).

| Term | Code name | Meaning |
| --- | --- | --- |
| Mod | `mod` (in Rust `mods`) | A folder with a manifest and a script that adds a panel, commands or notices to the app |
| Design | `design` | How the whole window looks and which mods stand where. Data only. Not a `layout`: that is the tree of tabs and panes and belongs to `session` |
| Permission | `permission` | Something a mod may do beyond drawing, agreed to by its owner. Not a `grant`: that is between people |
| Unseen | `unasked` | Its owner's choice, for one mod, that a line or a start is not shown to them first. Not an `approval_mode`: that is about requests of other people (🟡) |
| What a mod did | `deeds` | The list, on this computer only, of the lines a mod gave to agents and the agents it started. The limits are counted from it (🟡) |
| Gallery | `gallery` | The public list of mods and designs that people publish in repositories of their own. Being in it is no promise |

## Surfaces

A surface is the place where a person or an agent reaches Weavr. A surface carries no rules (WR-ARC-02).

| Term | Code name | Meaning |
| --- | --- | --- |
| Command line | `cli` | One-off commands |
| Terminal interface | `tui` | Workspaces, panes and the inbox inside a terminal |
| Web client | `web` | The interface used from a browser |
| MCP server | `mcp` | The interface that offers local agents a narrow set of Weavr tools |
| Desktop app | `desktop` | Windows, Linux and macOS application (next stage) |
| Mobile app | `mobile` | iOS and Android application. A first version is with testers (🟡) |

## Words shown to people

The desktop app and the web client speak of these concepts in everyday words, the same on both. Their translations are in the message catalogs. Code names, message fields and command names stay as in the tables above, and so do these documents.

| Term here | Shown as | Status |
| --- | --- | --- |
| Session | terminal | ✅ 2026-12-25, decided by: founder |
| Device | computer | ✅ 2026-12-25, decided by: founder |
| Inbox | Questions | ✅ 2026-12-25, decided by: founder |
| Grant | share; to share, to take back | ✅ 2026-12-25, decided by: founder |
| Request that asks an agent | question | 🟡 |
| Capability | what somebody may do, in a sentence: "May ask the agent" | 🟡 |
| Design | theme | 🟡 |

## Identifier prefixes

| Prefix | Meaning | Defined in |
| --- | --- | --- |
| `WR-PRD`, `WR-ARC`, `WR-UI`, `WR-CODE`, `WR-RS`, `WR-TEST`, `WR-SEC` | Knowledge base rules | `00`, `10`, `30`, `50`, `51`, `54`, `60` |
| `OQ-nn` | Open decision | `90` |
| `ADR-nnnn` | Decision record | `adr/` |
| `B0`–`B8`, `K0` | Roadmap steps | `14` |
| `T01`–`T12` | Two-device acceptance tests | [`specs/…-two-device-acceptance.md`](../specs/2026-12-21-two-device-acceptance.md) |
| `D-n`, `AC-n` | A decision and an acceptance criterion of one spec; they have meaning only inside that spec | The spec itself |
