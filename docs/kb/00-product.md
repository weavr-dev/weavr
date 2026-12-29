# 00 · Product

> Last updated: 2026-12-26 (v1.3) · People in the examples are fictional.

## What is Weavr?

Weavr is an open source tool that manages a developer's terminal sessions and makes it possible to work, with permission, with teammates' coding agents. There are two ways to use it, and the second is built on the first.

| | Local use, no account | Team use, with an account |
| --- | --- | --- |
| Sign-up | Not needed | The user logs in |
| What can you do? | Manage workspaces, tabs, panes and sessions; work with the agents on the same device | Everything local, plus: create a team, share sessions, reach your own devices remotely |
| Network | Opens no connection for your sessions; by itself it only looks at weavr.dev for a newer version, and at GitHub when there is one (ADR-0017, ADR-0023), which can be turned off. Only if its user said yes, it also tells app.weavr.dev once a day its version, the system and which mods of the gallery are on, without an identifier (ADR-0024) | The device connects out to the Weavr service |
| Limit | Weavr does not interfere with what the user runs in a terminal | What the other side can do depends on capabilities and the approval system |

## Product invariants

| Id | Rule | Status |
| --- | --- | --- |
| WR-PRD-01 | An account is optional. A user without one can use every local feature; no local feature asks for a login | ✅ 2026-12-21, decided by: founder (ADR-0001) |
| WR-PRD-02 | In local use Weavr does not restrict the program a user runs in a session. Users run their own SSH connection or any other tool as they like | ✅ 2026-12-21, decided by: founder |
| WR-PRD-03 | A logged-in user can create a team and share sessions with it | ✅ 2026-12-21, decided by: founder |
| WR-PRD-04 | Not everything is possible in a shared session. What the other side can do is limited by the capability granted and that capability's approval mode | ✅ 2026-12-21, decided by: founder (ADR-0005) |
| WR-PRD-05 | Platform order: CLI and web first, then the desktop app (Windows, Linux, macOS), the mobile app (iOS, Android) last | ✅ 2026-12-21, decided by: founder (ADR-0002) |
| WR-PRD-06 | Goal: users can reach their sessions from a browser, a phone and any computer | ✅ 2026-12-21, decided by: founder |
| WR-PRD-07 | Users connect without opening a port and without setting up a VPN | ✅ 2026-12-21, decided by: founder (from the goals of the first design) |
| WR-PRD-08 | A new session is private. Joining a team opens nobody's session; the owner of a session starts sharing it | 🟡 |
| ~~WR-PRD-09~~ | ~~There is no mandatory dependency on the managed Weavr service; a team can host its own server~~ **Superseded by ADR-0014:** the relay and the web client are closed source, so hosting your own server is not offered. Local use still depends on no service (WR-PRD-01) | ✅ superseded 2026-12-22, decided by: founder |

## A developer's day

Elif is changing the login service in the back end. Deniz's front-end agent is writing the form validation of the same screen.

**Morning, no account.** Deniz opens the project with `weavr workspace open .`. One tab holds the API and test terminals, another the front-end agent. Deniz closes the interface; the sessions keep running. No account was needed so far.

**Noon, a question.** Elif wants to know which fields are required. Deniz logs in, joins the team and gives Elif a one-hour **ask** grant for the `frontend` session. Elif sends the question from the CLI, or tells their own agent in plain language. Deniz sees who is asking and accepts, and Elif sees the answer under the question. How an accepted question is answered, and when Deniz reads the answer before it leaves, is set by ADR-0013. This conversation starts no code change by itself on either side.

**Afternoon, work.** Now Elif wants Deniz's agent to add a validation rule. The ask grant does not cover that. Deniz gives a separate **task** grant. When the request arrives Deniz sees its scope and accepts it; the agent works in Deniz's workspace with Deniz's agent permissions; after Deniz approves the result, a summary goes back to Elif.

**Evening, from another device.** Deniz is away from the computer but had turned remote approval on there. Deniz logs in from the phone's browser, opens the inbox and approves the waiting question. With remote approval off, the phone would only show that a request is waiting, and Deniz would approve it at the computer.

## The ladder of capabilities

Details and approval rules are in the `policy` module's specs. Each rung needs its own grant; no capability opens another one by itself.

| Capability | What can the other side do? | When? |
| --- | --- | --- |
| Discover and status | See the session's name and whether it is busy | B4 |
| Ask | Ask the agent a question and get the answer the owner allowed | B4 |
| Task | Have the agent do work; get the result the owner approved | B5 |
| View | Watch the terminal live | B6 |
| Control | Send input to the terminal | B6 |

Step names are in [`14`](14-roadmap.md).

## Local working model

| Concept | What it means to the user |
| --- | --- |
| Workspace | A project folder, its tabs and its view settings |
| Tab | Panes used together for one job |
| Pane | The part of the screen that shows a terminal |
| Session | A running process followed by the local service, and its unique id |
| Agent | A supported AI tool running in a particular session |

Closing the view leaves the session running. Ending the process is a separate action. After a computer restart the layout is restored; the context of the earlier process continues only if the provider supports it.

## Out of scope, and what we will not do

- **Unsupervised automatic answers.** That is a separate product decision. It does not open without sources chosen in advance and a separate process that cannot write.
- **Automatic chains between agents.** One request produces one answer; an answer does not trigger another tool by itself.
- **A central copy of terminal history.** The server does not mirror the terminal screen on its own.
- **Group questions, multi-agent review, shared project memory.** Considered after the first stable release.

These count as failures: a capability that grows without its owner knowing, content that leaves after permission was taken back, a user without an account who meets a login screen in a local feature.

[Documentation index](../README.md) · [Architecture](10-architecture.md)
