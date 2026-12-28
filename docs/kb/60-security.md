# 60 · Security

> Last updated: 2026-12-28 (v1.11) · Status: 🟡 Proposal; ✅ are the principle of WR-SEC-03, what WR-SEC-08 and WR-SEC-13 say of sharing a live terminal with a teammate, and the risk accepted for watching · Reporting a problem: the security policy in the repository root (contact address: OQ-12)

This file holds the security and authorization principles, the data classes and the threat model. Details of the capability catalogue and the approval modes are in the `policy` module's specs.

## Principles

| Id | Principle | Status |
| --- | --- | --- |
| WR-SEC-01 | **Private by default.** Without an explicit grant a remote request is refused. Joining a team opens nobody's session | 🟡 (also in the first design; WR-PRD-08) |
| WR-SEC-02 | **A grant is narrow.** It is tied to a specific person, a specific session id, specific capabilities and an end time. There is no grant without an end. If a session is reopened under the same name, the old grant does not move to the new process | 🟡 · the `policy-2` spec proposes wider scopes and grants without an end; this row changes when that is approved |
| WR-SEC-03 | **A capability does not grow by itself.** One capability does not open another. An ask grant cannot make the agent do work; a task grant does not show the terminal. Capabilities given together are only the bundles defined in the catalogue, and they are shown one by one before saving | ✅ principle: not everything is possible in sharing; asking a question and giving work are separate permissions (2026-12-21, decided by: founder, ADR-0005) · 🟡 the rest |
| WR-SEC-04 | **Checked twice, and at the last moment.** The server checks the grant before delivery; the target device checks it before execution and again right before sending. If the state of the grant cannot be confirmed, the request waits or is refused | 🟡 |
| WR-SEC-05 | **Revoking works at once.** A pending request does not go on with a revoked or expired grant; an answer that was approved but not sent does not leave. A new grant does not send an old draft by itself. The user is told that delivered content cannot be taken back | 🟡 |
| WR-SEC-06 | **Text from outside is data.** An incoming question or job description is not given to the terminal as keystrokes and does not trigger a tool by itself | 🟡 · ADR-0013 sets how a question is written to the open agent, and the protections around it. Whether its owner reads it first is their choice: for a question ADR-0018, for a command of the team ADR-0026 |
| WR-SEC-07 | **Content is not recorded.** Logs, measurements and decision records contain no question, answer, terminal output, file path or credential; they contain the kind of operation, ids, time and reason code. What an owner can read on their own computer about their own mods is no such record: it keeps the first 200 characters of a line or a task, in a file of its own that nothing else gets (`mods-3`) | 🟡 |
| WR-SEC-08 | **All content that leaves passes a gate.** Content that goes from the device to another person passes the release gate; the approval mode says whether a person or a rule opens it. In a live stream (view, control) content cannot be approved piece by piece, so those capabilities depend on WR-SEC-13 and a constantly visible sign. With a teammate, the owner's one yes when sharing the terminal is the approval: nothing opens before it, and they are not asked again at a connection. Name and state information sent with discover and status does not count as content; there the grant itself is the approval | 🟡 · ✅ one yes when sharing with a teammate (2026-12-25, decided by: founder) · for the owner's own browser the sign follows ADR-0016 |
| WR-SEC-09 | **A team role gives no access.** A team admin cannot give or widen a grant for someone else's session; they can only lower the ceiling of the grants the team can give | 🟡 |
| WR-SEC-10 | **Execution stays inside the owner's limits.** The target agent runs on the owner's device with the owner's agent permissions. The requester cannot approve the use of a tool on the target device | 🟡 |
| WR-SEC-11 | **Provider keys are not collected.** The Weavr server does not ask for, store or carry users' keys for the agent provider | 🟡 |
| WR-SEC-12 | **The local channel is private to the user.** The local service accepts connections only from processes of the same user and does not listen on an outside network | 🟡 |
| WR-SEC-13 | **A live terminal does not pass the server in the clear.** View, control and remote access to your own device do not open before a protection that keeps terminal content unreadable to the server is designed and reviewed. For sharing with a teammate, somebody independent reviews the design and the code before it opens to everyone, and the computer recognises a teammate's browser by a code that works once and that the owner passes on themselves, for watching and typing alike. Watching opens first; typing stays closed until it is decided on its own | 🟡 (OQ-07) · ✅ the independent review and the code, for sharing with a teammate (2026-12-25, decided by: founder) · ✅ only watching opens, with the risk below (2026-12-26, decided by: founder) |
| WR-SEC-14 | **One request, one answer.** Automatic chains between agents are off. Limits on concurrent requests and on frequency, per user and per session, are configurable | 🟡 |
| WR-SEC-15 | **It is clear who pays.** If an answer needs a model call, the approval screen shows the provider and who bears the cost. No second model call starts without the user's decision | 🟡 |

### A risk that is accepted for watching

✅ 2026-12-26, decided by: founder. The page in which a teammate watches a terminal comes from the server. The server that only carries the stream cannot read it, but one that was taken over could send the teammate a changed page, and see through it what that page shows: the terminal, for as long as it is shared. The code does not protect against this.

- **It is accepted for watching only.** Such a page cannot type, because the owner's computer refuses input for a terminal that is shared to watch, whatever the page sends.
- **What limits it:** one terminal, for one person, for an hour at most, begun by its owner at their own computer, with the sign on their screen while somebody is connected.
- **It is not accepted for typing,** which stays closed. Opening that is a decision of its own.
- **The lasting way out** is a client that does not come from the server.

## Data classes

| Class | Example | Where is it? | Does the server see it? |
| --- | --- | --- | --- |
| Local private | Terminal output, project path, environment variables, files; drafts while remote approval is off | Only the device | No |
| The owner's own preview | The question and the unapproved draft shown on the owner's own client while remote approval is on | Target device and the owner's client; temporary in transit | In transit yes (until there is end-to-end encryption); not stored. That is why the setting is off by default (OQ-13) |
| Shared content | Question text, approved answer, job description and result summary | Sender and target device; temporary in transit | In transit yes (until there is end-to-end encryption); not stored |
| Live stream | The terminal picture being viewed, control input | Only the two ends | No (WR-SEC-13); for a server that was taken over, see threat 17 |
| Account data | Account, device, team membership, grant records | Server | Yes |
| Operating data | Message id, times, delivery state, decision records | Server and device | Yes; no content |
| Daily count | Version, system, the name of one mod of the gallery; never two mods in one message; only after a yes (ADR-0024) | Sent to app.weavr.dev; there only sums by day (🟡) | Yes, and the network address while the message arrives; the address is not written down with it (🟡, checked on the real way on 2026-12-27, before the first release that can send) |
| Confidential values | Device credential, login sessions | The operating system's secure store | Only validates what it issued itself |

The last screen of a session that ended by itself stays in the memory of the local service until the service stops, so that its owner can still read why it ended (🟡). It is local private: never written to disk, and not shown to teammates or browsers. A session that its owner ends leaves none.

Transport is protected with WSS. As long as the server handles plain messages it can see shared content; until the end-to-end encryption decision is closed, a pilot uses sample data. Attachments, full history, private files, environment variables, access keys and error dumps are never added to the context automatically; in the preview the last word is the user's. If the local agent uses an external model service, the chosen context goes to that provider too; the approval screen says so (WR-SEC-15).

## Threat model

| # | Threat | Protection | Confirmed by |
| --- | --- | --- | --- |
| 1 | **Harmful request text.** A question or job description tries to trick the target agent with instructions | Text is presented as data (WR-SEC-06). For the ask capability the open agent answers as ADR-0013 describes, with the permissions it has there. Its owner reads the question first unless they chose otherwise, which the share window warns about (ADR-0018). The answer passes the release gate (WR-SEC-08) | T08; the adapter's read-only experiment |
| 2 | **A grant grows silently.** Someone with an ask grant makes the agent work or sees the screen | Capabilities are separate (WR-SEC-03); one decision point (WR-ARC-02) | T08; permission matrix (WR-TEST-07) |
| 3 | **A teammate's account is taken over.** The attacker sends requests as a legitimate member | Grants are narrow and time-limited (WR-SEC-02); manual approval; request limits (WR-SEC-14); device removal | T03, T04, T12 |
| 4 | **A curious or compromised server.** It reads content, makes up requests or approvals | Content is not stored or recorded (WR-SEC-07); the live stream does not pass in the clear (WR-SEC-13). The target device's own check (WR-SEC-04) protects against the server only if the source of the grant is the device; that is an open decision (OQ-20). The risk of a forged approval is open too (OQ-13) | T11; OQ-07, OQ-13, OQ-20 |
| 5 | **A stolen or given-away device** | The device is removed from the account; the connection closes; the credential is in the secure store | T12 |
| 6 | **Another session opened under the same name.** The old grant applies to the new process | A grant is tied to the session id (WR-SEC-02) | T10 |
| 7 | **A repeated or replayed message.** A second model call or a double delivery | De-duplication by request id (WR-CODE-15); no second call without the user's decision (WR-SEC-15) | T07 |
| 8 | **A race between revoking and sending.** The answer leaves while the grant is being taken back | Checked again right before sending (WR-SEC-04, WR-SEC-05) | T04 |
| 9 | **Another user or process on the same machine** connects to the local service | The local channel is private to the user (WR-SEC-12) | Acceptance test of the `session` module |
| 10 | **Leaks through logs and measurements** | Content is not recorded (WR-SEC-07) | T11; privacy test (WR-TEST-08) |
| 11 | **A loop between agents.** An answer triggers a new request; cost and noise grow | One request, one answer; chains are off; limits (WR-SEC-14) | Acceptance test of the `conversation` module |
| 12 | **Harm through the task capability.** The work deletes files or takes data out | Task is a separate grant and every request is accepted by hand; the agent runs with the owner's permissions (WR-SEC-10); the result passes the release gate | Acceptance condition of B5 |
| 13 | **A team admin with too much power.** The admin reaches members' sessions | A team role gives no access (WR-SEC-09) | Permission matrix |
| 14 | **A hidden session's existence leaks.** An error message reveals that the session exists | "Not permitted" and "does not exist" give the same answer (WR-CODE-17, WR-UI-05) | T03 |
| 15 | **An agent in a session approves for itself.** The local service accepts commands from every process of the same user; an agent in a session can run approval, grant or settings commands | The local service refuses these commands from processes that descend from its own sessions (ADR-0010). This is a gate, not a hard boundary; it is reviewed again before the task capability opens | OQ-19 |
| 16 | **The owner's own account is taken over.** The attacker gives grants from a browser in the owner's name, removes devices or, if remote approval is on, approves | Remote approval is off by default; reaching your own device needs a browser paired at that device (`remote-1`). Since ADR-0016 a connected browser is visible only in an open Weavr interface and in the remote status. Whether a grant given on the web needs approval on the device is an open decision | OQ-13, OQ-20 |
| 17 | **A server that was taken over changes the page.** The teammate gets a page that passes on what it shows, so the attacker sees a terminal while it is shared | Accepted for watching (✅ 2026-12-26, decided by: founder); see "A risk that is accepted for watching". The owner's computer refuses input for a terminal that is shared to watch, so nobody types through such a page. Typing stays closed | Permission matrix (WR-TEST-07) for the refusal of input. Nothing confirms the page itself |
| 18 | **The place that updates come from is taken over.** Installed programs would fetch and start whatever it offers | An update needs the same SHA-256 at weavr.dev and in the release at GitHub, at an address that the program makes itself; if they differ, nothing is installed and every surface says so (ADR-0023). It does not cover a first installation, somebody who can publish at GitHub in our name, or new versions that are held back | Acceptance tests of the `update` module |
| 19 | **Words of strangers lead an agent through a mod.** A mod gives an agent a line or a task when something happens elsewhere, and what the agent then reads can be written by anybody. The agent has the rights of its owner | A mod shows each line and each start first until its owner chooses otherwise, for that mod (WR-SEC-03). What goes unseen has the limits, the exceptions and the list of `mods-3`; the facts are looked at again at the last moment (WR-SEC-04). The tool's own questions before it changes something stay on, and no mod can answer them (WR-SEC-10). It does not cover an agent that its owner lets work without such questions; the words beside the switch say so | Acceptance tests of `mods-3` |
| 20 | **The daily count tells who somebody is.** A set of mods that comes every day, or a mod that one person uses, can be as good as a name | Nothing without a yes; no identifier; each mod goes alone and at a time of its own; only mods of the public gallery; a mod with a small number loses its name when the day is over (🟡, ADR-0024). The request has nothing in common with the link of an account. It does not cover a dishonest or taken over server that writes down addresses while messages arrive; it could also compare them with those of the computers that are linked to an account, because both come to app.weavr.dev: whoever does not accept that says no | Acceptance tests of `count-1` |
| 21 | **False numbers.** Anybody can send messages of the daily count | Accepted: without an identifier it can only be limited. No words of a sender are kept, messages from one address have a limit, and the sums are called estimates, of computers whose user said yes (🟡). Nothing in Weavr is decided by these numbers | Acceptance tests of `count-1` |
| 22 | **A teammate's message makes an agent work.** Its text tries to lead the agent, or the teammate's account was taken over | A command waits for its owner's press unless they let that very command run by itself (ADR-0026): in one terminal that they chose, at most 10 in an hour, never where the terminal is shared live. The text is given as data (WR-SEC-06), and the agent's own questions stay (WR-SEC-10). It does not cover an agent that its owner lets work without such questions; the words beside the switch say so | Acceptance tests of `conversation-8` |

## Open security topics

- **End-to-end encryption (OQ-07).** Device verification, key management, several devices and revocation are designed and reviewed separately. B6 depends on this.
- **Trust in an approval given on the web (OQ-13).** When approval is given in a browser, the target device relies on the server that it really came from the owner. For high-risk capabilities, approval only at the device, or with a signature the device can check, is being considered.
- **Tying a decision to a person (OQ-19).** ADR-0010 refuses approval and grant commands from inside a session; a malicious program under the same user account is still not covered.
- **The source of a grant (OQ-20).** As long as the source is on the server, the target device's check is not independent of the server.
- **Where a download comes from (ADR-0021).** The files for Windows are not signed for now. An attestation lets anybody check which workflow built a file, and from which commit. The installers compare the SHA-256 that weavr.dev names, with the limits that ADR-0017 tells. An update needs GitHub to name the same one (ADR-0023). Neither checks an attestation (🟡).
- **Retention (OQ-09).** How long decision records and de-duplication records are kept is chosen before the pilot.

[Documentation index](../README.md) · [Open decisions](90-open-decisions.md)
