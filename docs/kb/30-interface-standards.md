# 30 · Interface standards

> Last updated: 2026-12-25 (v1.3) · Status: 🟡 Proposal · Web technology: closed (OQ-25: TypeScript, React, xterm.js)

This file holds the design rules shared by all surfaces. A particular screen or command is described in the spec of its module.

## Shared rules

| Id | Rule |
| --- | --- |
| WR-UI-01 | **Same thing, same name.** A concept appears on every surface under its name in [`01`](01-glossary.md). The desktop app and the web client show the everyday word that [`01`](01-glossary.md#words-shown-to-people) gives for it, the same on both; commands keep their names (✅ 2026-12-25, decided by: founder) |
| WR-UI-02 | **Local and remote are always told apart.** Everything that belongs to a remote device or to someone else's session carries the device name and the owner. Colour alone never carries the difference |
| WR-UI-03 | **The approval screen is complete.** A request for approval shows together: who is asking, from which device, with which capability, for which session, what they want, what leaves the device if approved, and the time left. If one of these is missing, the approve button is not active |
| WR-UI-04 | **Preview before granting.** Before a grant is saved, a summary shows "will be able to, will not be able to, until when" |
| WR-UI-05 | **An error message says three things:** what happened, why, and what the user can do. A user without permission never gets a message that reveals a hidden session exists |
| WR-UI-06 | **The web is responsive from day one.** Every screen works at widths of 390, 768 and 1280 pixels. The inbox is fully usable on a phone; approval can be given there too if remote approval is on at the target device |
| WR-UI-07 | **Four states are designed:** loading, empty, error, offline. If the last known state is shown, its time is written |
| WR-UI-08 | **Text is not embedded in code.** Every text a user sees comes from the message catalog ([`50`](50-coding-standards.md)) |
| WR-UI-09 | **Notifications carry no private content.** By default a notification or lock-screen summary does not show the text of a question or an answer |
| WR-UI-10 | **Sharing is visible and can be cut off.** While a session is being viewed or controlled, a constant sign stays on the owner's screen and one action ends the sharing. For a browser connected with the owner's **own** account, ADR-0016 applies instead: an open Weavr interface shows a red sign whose menu cuts the browser off, and no separate window is opened (✅ 2026-12-23, decided by: founder) |
| WR-UI-11 | **What cannot be undone is said.** Next to the send button it says that a delivered answer cannot be taken back |

## Command line

1. **Form:** `weavr <noun> [<verb>] [target] [options]`. Frequent jobs are a single word (`weavr sessions`, `weavr inbox`). The command is `weavr`, the package `weavr-cli` (✅ 2026-12-21, decided by: founder). If the machine already has another `weavr`, the installer does not overwrite it and warns.
2. **Writing a target:** `@user/session`. If an alias matches several sessions, the command shows device and workspace and asks which one; it does not guess.
3. **Output:** The default output is for people. `--json` gives the same information to machines with stable field names. Field names that scripts rely on are a contract.
4. **Exit codes (🟡):** `0` success, `1` unexpected error, `2` usage error, `3` permission denied, `4` target not reachable, `5` time ran out. A `not_available` answer always ends with `3`, whatever the reason; the exit code does not reveal whether the session exists. When the waiting time runs out, the request is not cancelled; the command prints the request id.
5. **Non-interactive use:** If output does not go to a terminal, the command asks nothing. If an action that needs confirmation is called without it, it ends with `2` and names the option needed.
6. **A command that needs no login asks for none.** Local commands work without an account (WR-PRD-01). If a command needs an account and nobody is logged in, it says why and names `weavr login`.
7. **Colour and symbols** only support; the information is also in the text.

## Terminal interface

1. Workspaces are on the left, panes in the middle, the active device and connection state at the bottom.
2. The inbox is a view of its own; a waiting request does not mix with the terminal being typed in and does not arrive there as keystrokes.
3. The screen itself names no keys and counts nothing that its lists already show (✅ 2026-12-23, decided by: founder). Every operation can be done with the mouse and with the keyboard, and the keys are listed in a window of their own (🟡).
4. Workspaces and tabs can be moved and stay where their owner puts them; using one does not change its place (✅ 2026-12-23, decided by: founder). Every surface shows the same order (🟡).

## Web

1. **One source of style.** Colours, spacing, type and shadows come from a single design-token file; screens do not set colours or sizes by hand.
2. **A limited set of components.** Screens are built from approved shared components. Adding a component library needs the founder's approval ([`02`](02-working-guide.md) rule 7).
3. **A screen is described in its spec as a component tree;** a picture mock-up is not a decision.
4. **Light and dark themes** are supported with the same design tokens.
5. **Accessibility:** keyboard navigation, visible focus, enough contrast and screen-reader names are required from day one.
6. **The web carries no rules.** Hiding a button is not authorization; the decision is made on the server and on the target device (WR-ARC-02).

## Screen inventory (starting point, 🟡)

| View | What does it show? | Surface | Step |
| --- | --- | --- | --- |
| Terminal view | Workspaces, panes, connection state | TUI | B1 |
| Devices | Devices of the account, last seen, removing a device | CLI, web | B3 |
| Team | Members, roles, invites | CLI, web | B4 |
| Team sessions | Sessions with a discover grant; busy, idle, offline | CLI, web, MCP | B4 |
| Inbox | Waiting requests and the approval screen | CLI, TUI, web | B4 |
| Grants | Grants I gave and got; taking back one grant or all grants of a session | CLI, web | B4 |
| Conversation | The request, its state and its answer; the source of the answer | CLI, web, MCP | B4 |

[Documentation index](../README.md) · [Coding standards](50-coding-standards.md)
