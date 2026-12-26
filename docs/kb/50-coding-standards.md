# 50 · Coding standards

> Last updated: 2026-12-26 (v1.2) · Status: 🟡 Proposal · Independent of language; how the rules apply in Rust is in [`51`](51-rust.md)

## Basic principles

| Id | Principle |
| --- | --- |
| WR-CODE-01 | **Readable before short.** Code is written for the next person or agent |
| WR-CODE-02 | **One responsibility.** A function does one thing; a function beyond about 40 lines is looked at again |
| WR-CODE-03 | **A rule in one place.** The same rule is not written twice. Early validation in a surface is exempt; it exists only for quick feedback |
| WR-CODE-04 | **Explicit beats implicit.** No magic numbers; a value that can change comes from configuration, a technical constant has a name |
| WR-CODE-05 | **Errors are not swallowed.** A caught error is either handled or passed up with context |
| WR-CODE-06 | **Return early.** Guard conditions instead of nested ones |
| WR-CODE-07 | **No dead code.** Commented-out code does not enter the repository; Git keeps history |

## Layers

Every module is thought of in the same four layers. Dependencies point inwards: an outer layer knows the inner one, never the reverse.

| Layer | What is in it? | What does it not know? |
| --- | --- | --- |
| Surface | CLI command, screen, MCP tool; turns input into a command and shows the result | Rules, storage |
| Application | Commands and queries; calls the permission check, orders the steps, has the decision record written | The form of the surface |
| Core | Rules, state transitions, value types. No network, disk or clock | Everything else |
| Infrastructure | Storage, network, virtual terminal, provider and operating-system connections; implements the interface the core defines | The surface |

| Id | Rule |
| --- | --- |
| WR-CODE-08 | **The core is pure.** Time, randomness and id generation are given to the core from outside; tests fix them (WR-ARC-10) |
| WR-CODE-09 | **State changes through a command.** A record's state is not written directly; it changes through a named command such as `accept`, `release`, `decline`, `revoke` (WR-ARC-08) |
| WR-CODE-10 | **The permission check is in the application layer** and is the same call for every surface. A check in a surface is not authorization (WR-ARC-02) |
| WR-CODE-11 | **Code specific to a provider or operating system is in the infrastructure layer.** Core and application see it only through an interface (WR-ARC-07) |
| WR-CODE-12 | **Only the published interface is open outside a module.** The architecture test catches code that uses another module's internal type (WR-TEST-09) |

## Language and naming

| Item | Language | Example |
| --- | --- | --- |
| Names of code, files, modules, message fields, commands and options | English | `revoke_grant`, `target_session_id`, `--duration` |
| Constant values and state names | English, ASCII | `pending_approval`, `ask` |
| Text the user sees | Not embedded in code; a message catalog key. The default language is English, and Turkish is available (OQ-16, closed) | `grant.preview.expires` |
| Documents | English (✅ 2026-12-22, decided by: founder, ADR-0015) | |
| Comments and commit messages | English ([`02`](02-working-guide.md) rule 14) | |
| Terms | The code name in [`01`](01-glossary.md) | `grant` (✗ `permission`, ✗ `share`) |

No abbreviations; apart from established names in the glossary, new ones are not added.

## Comments and documentation

- A comment explains **why**; the code says **what**.
- Code that applies a rule carries the rule's id: `// WR-SEC-04: the grant is checked again right before sending`.
- A temporary solution that hangs on an open decision is marked with its id: `TODO(OQ-06): …`. A `TODO` without an owner is not written.
- Every interface a module publishes has a short description: what it does and which error it returns.

## Contract standards

Shared rules for envelopes between devices, calls between the local service and a surface, and the server API. The envelopes themselves are in the `protocol` module's specs.

| Id | Rule |
| --- | --- |
| WR-CODE-13 | **Every contract is versioned.** An unsupported version or a missing required field is refused without any side effect |
| WR-CODE-14 | **Identity comes from the server or the connection.** A user or device name in the message body is not trusted |
| WR-CODE-15 | **Every request with a side effect can be de-duplicated.** It carries a unique id; the same id with the same content returns the earlier result, with different content it returns an error |
| WR-CODE-16 | **Time is UTC** and is carried as ISO 8601. Showing it is the surface's job |
| WR-CODE-17 | **Errors are structured.** An error carries a code, a short description and the related request id if there is one. The code is stable; the text may change. A denied permission does not reveal that a hidden resource exists |
| WR-CODE-18 | **Adding a field is compatible, changing a meaning is not.** A field or message type whose meaning changes gets a new name |
| WR-CODE-19 | **Ids cannot be guessed and show their kind.** Example form: `dev_…`, `ses_…`, `grt_…`, `req_…`, `msg_…` (🟡) |

## Logging and measurement

- Logs are structured and can be followed by a request id.
- Logs, measurements and error reports **carry no content:** no question or answer text, terminal output, local file path or credential (WR-SEC-07). A test confirms this (WR-TEST-08).
- Usage measurement is off by default; turning it on is the user's choice (🟡). For the daily count this is a firm rule (✅ 2026-12-26, decided by: founder, ADR-0024).

## Dependencies

- A new dependency is written in the PR with its reason and licence ([`02`](02-working-guide.md) rule 7).
- The source, version and licence of every component in a distributed package is recorded. A component with an unknown licence is not distributed.
- The core layer cannot depend on a provider SDK or a surface library.

## Code review checklist

**Correctness**
- Is the rule (`WR-…`) and the acceptance criterion applied correctly and completely? Are the edges right (the exact moment time runs out, the exact moment a limit is passed)?
- Does state change through a command, is there a permission check, is the decision record written?

**Design**
- Are layer and module boundaries kept? Is only the published interface used?
- Is a value that can change written as a constant?
- Does it follow the approved spec and plan? Is any deviation written in the PR?

**Security**
- Does every surface reach the same decision?
- Is there content, a file path or a confidential value in the logs?
- Is text from outside treated as data, or as a command or keystrokes?

**Tests**
- Is the change in behaviour tested? Does the test name the rule's id?
- Does the test describe behaviour, or repeat the implementation?

[Documentation index](../README.md) · [Test strategy](54-test-strategy.md)
