# 90 · Open decisions

> Last updated: 2026-12-29 (v1.5)

Topics that wait for a decision are kept here. Ids are not reused; a closed topic is not deleted, it stays as "Closed" with the place where the decision is written. Once the repository is public, new questions are better opened as GitHub issues (🟡); this file then stays as the index.

When a decision is made, the date, the options considered, the reason and the accepted limits go into an ADR.

## Decisions that block implementation

| Id | Question | Starting proposal (🟡) | Evidence that decides it | What does it block? |
| --- | --- | --- | --- | --- |
| OQ-14 | Which operating system is verified first? | Start with Windows | The virtual terminal experiment; other platforms the team needs | The acceptance environment of B1 |

## Decisions that block a particular step

| Id | Question | Starting proposal (🟡) | Evidence that decides it | What does it block? |
| --- | --- | --- | --- | --- |
| OQ-06 | If the sender is offline when the owner approves the answer, where and how long does the answer wait? | It waits on the target device; the server keeps only the state; it is delivered when the sender connects while the target is online | Need for offline delivery, deletion policy | `conversation-1`, B4 |
| OQ-09 | How long are de-duplication records kept? Decision records at the server: twelve months (✅ 2026-12-27, decided by: founder) | At least as long as retries are allowed | Legal requirements, storage cost | B4 pilot |
| OQ-15 | What are the longest grant durations, the default request limits and the scope of team policy? Can a grant be given to a whole team? | Ask 24 hours, task 8 hours, view and control 1 hour; a team admin can only narrow; no grant to a whole team | Use seen in the first pilot | Approval of `policy-1`. `policy-2` records what the founder asked for since (longer and unlimited grants, everyone on a team) |
| OQ-07 | How is end-to-end encryption designed? | Sample data in the pilot; a separate design and review before real use and live streams | Trust in the server, several devices, recovery needs | B6; a pilot with real data. `remote-1` proposes an answer for your own devices only, `remote-2` one for a teammate. **Still open:** who reviews the design and the code independently, and when. Watching a teammate's terminal does not wait for it any more: the founder accepted that risk, for watching only (✅ 2026-12-29, [`60`](60-security.md)). Typing in one waits for it. For the messages, questions and answers of a team, which the server can read in transit today, ADR-0028 decides that they are encrypted end to end, and how (✅ the goal: 2026-12-29, decided by: founder · 🟡 the details); the messages come first (`conversation-10`) and do not wait for the review. 🟡 Also proposed: a way to one's own terminals that does not depend on a page from the server |
| OQ-13 | Should the owner be able to approve from another device or a browser? If so, how does the target device trust that approval, and is it acceptable that an unapproved draft passes the server? | Remote approval is a setting turned on at the device, off by default. While off, the web shows only who a waiting request is from, its capability, its session and the time left; approval is given at the device. While on, the question and the draft go to the owner's client in transit; the price is that, until there is encryption, the server can see the unapproved draft in transit. For task, view and control, approval only at the device or with a signature the device can check | Threat model review; whether users expect to approve from a phone | `conversation-1`, B4; B5, B6 |
| OQ-19 | An agent running in a session can also run approval, grant and settings commands. How is it ensured that the decision comes from a person? | The local service refuses approval, grant and settings commands from processes that descend from sessions it manages; it accepts them only from an interactive prompt outside a session. Built as ADR-0010 describes. A program that has itself started outside Weavr is not told from a person; for sharing a terminal to watch that is accepted (✅ 2026-12-29, decided by: founder), for typing it is not | Whether operating systems let us tell a process's origin reliably | Acceptance of B4; must be reviewed before B5 opens |
| OQ-20 | Is the source of a grant the server, or the device that owns the session? With which envelopes do changes of grants, membership and policy reach the device; how does revoking work while the device is offline; who writes the final state of a pending request when membership ends, a device is removed, the user logs out or a team is deleted; does a grant given on the web need approval on the device? | Let the source be the device that owns the session: the grant is created or approved on the device, the server keeps a copy, revoking on the device works at once. ADR-0028 takes this up as its third slice, with a share tied to an account and its known computers (🟡) | The level of protection expected against a compromised server | `policy-1`, `protocol-1`, `conversation-1`; B4 |
| OQ-21 | A browser is not a device. What identifies a browser client; which path does it use for questions, answers and remote approval; what happens to an answer that arrives while the tab is closed? | A browser session gets a client id; transport is designed together with the web shell | The decision on OQ-02 | `protocol-1`, `conversation-1`; B3, B4 |
| OQ-22 | What does "read-only" cover in the ask capability: which files, network and external tools? Which adapter features are mandatory; is the adapter checked before the owner accepts; how does "answer with a chosen summary" work; does a grant go on if the agent or the folder changes in the same session? | Read-only: no writing, no commands, no network or external tools, reading only inside the workspace. For a question from someone else, `read_only` and `no_context_pollution` are mandatory | Provider experiments (K0 P1) | `adapter-1`, `conversation-1`; B2, B4 |
| OQ-23 | Missing details of the decision order: a code and request state for each refusal, one table for delivery and request states, dependencies between capabilities, duration per capability, overlapping grants, the effect of a narrower policy, which team counts when there are several, whose clock counts, what triggers delivery of a waiting answer | One table in the next version of `policy-1` and `protocol-1` | Spec review | The second version of `policy-1` and `protocol-1`; the B4 plan |
| OQ-24 | Can someone without a grant ask the session's owner for one? The texts say "ask for permission" but there is no command and no envelope for it | A request without content, open only to teammates; in its own slice | Use in the pilot | Its own slice; after B4 |
| OQ-26 | Does the question about the daily count (ADR-0024) say enough for a yes to hold? The page about privacy is on weavr.dev and names who is responsible and an address (✅ 2026-12-27, decided by: founder) | Ask first and send nothing without a yes (decided); change the texts if a lawyer asks for it | The answer of a lawyer, for the EU (GDPR, Article 5(3) of the ePrivacy Directive) and for Türkiye (KVKK) | Nothing; a new question to everybody if the text has to say more |

## Decisions that block a module boundary

| Id | Question | Starting proposal (🟡) | What does it block? |
| --- | --- | --- | --- |
| OQ-18 | Where is the alias in `@user/session` resolved to the id of a session on another device; how does the news that a session ended reach the grant on the server? `relay` and `policy` do not know the `session` module | The target device announces the alias, id and end of its shared sessions over its link; the announcement belongs to the `relay` module's status feed slice; `policy` listens to the end as an event. Resolving happens on the server, filtered by the discover grant | `relay-2`, `conversation-1`, `policy-1`; B4 |

## Project and governance decisions

| Id | Question | Starting proposal (🟡) | What does it block? |
| --- | --- | --- | --- |
| OQ-10 | Who is recorded as the copyright holder? | No name is written before the rights of the founder, and of an employer or company if any, are clear | The licence notice of the first package |
| OQ-11 | Is the name Weavr permanent? | Kept as a working name; a trademark check before public promotion | Product site, package release |
| OQ-12 | What is the private contact for security reports and the code of conduct? | Turn on GitHub's private security reporting; choose a contact address for the code of conduct | A concrete address in the security policy, the code of conduct |

## Closed

| Topic | Decision | Record |
| --- | --- | --- |
| Is an account mandatory? | No; local use needs none | ADR-0001 |
| Platform order | CLI and web → desktop → mobile | ADR-0002 |
| Licence | Apache-2.0 | ADR-0003 |
| Development flow and the `main` rule | Spec → plan → TDD → PR; nothing is written directly to `main` | ADR-0004 |
| Language and frameworks (OQ-01) | Rust core; CLI with Clap, TUI with Ratatui, desktop with GPUI; mobile with Flutter; SQLite on the device | ADR-0006 |
| Where the web client is served (OQ-02) | From the same address as the relay, after login; a local web interface without an account comes in a later slice | ✅ 2026-12-21, decided by: founder |
| First providers (OQ-03) | All the known ones (Claude Code, Codex, OpenCode, Antigravity); the order of verification is in `adapter-1` | ✅ 2026-12-21, decided by: founder |
| Command and package name (OQ-04) | Package `weavr-cli`, command `weavr`. If the machine has another `weavr`, the installer does not overwrite it and warns | ✅ 2026-12-21, decided by: founder |
| Login method (OQ-05) | Login with GitHub (device code flow for the CLI); designed so that other OIDC providers can be added | ✅ 2026-12-21, decided by: founder |
| Where the relay runs (OQ-08) | Closed. It concerns the closed service and is not described here (ADR-0014) | ✅ 2026-12-21, decided by: founder |
| Default language of the interface (OQ-16) | English; Turkish with `WEAVR_LANG=tr` | ✅ 2026-12-21, decided by: founder |
| Are the design documents translated to English? (OQ-17) | Yes: the documentation lives in the repository, in English | ADR-0015 |
| Web client technology (OQ-25) | TypeScript, React and xterm.js | ✅ 2026-12-21, decided by: founder |
| What is allowed in sharing? | The trio of capability, grant and approval mode | ADR-0005 |
| Can a team host its own server? | No; the relay and the web client are closed source | ADR-0014 |
| Name of the GitHub organization | `weavr-dev` | Founder's decision form, 2026-12-21 |

[Documentation index](../README.md)
