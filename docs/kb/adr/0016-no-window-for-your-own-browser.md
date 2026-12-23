# ADR-0016: Your own browser opens no window on the computer

- **Status:** Accepted
- **Date:** 2026-12-22
- **Decided by:** Founder
- **Related:** WR-UI-10, WR-SEC-08, WR-SEC-13, `remote-1` (D-5 superseded), threats 5 and 16 in `60`

## Context

With remote access, a user opens the terminals of their own computer in a browser. `remote-1` required a constant sign on the computer: if no Weavr interface was open, the local service opened a small window on Windows, and on other systems the connection was refused. In daily use the window came to the front while the program should simply run in the background. The person connecting is the owner of the computer, using their own account and a browser paired at that computer.

## Options

1. **Keep the window.** Always visible, but disturbing for the owner's own use.
2. **No window; keep the marker in an open interface.** The service stays in the background.
3. **No sign at all.** Nothing would tell the owner, not even an open interface.

## Decision

Option 2, for a browser connected with the owner's own account:

1. No separate window is opened on the computer.
2. An open Weavr interface still shows the marker, and one action there cuts the browser off and turns remote access off. Since 2026-12-23 the marker is a red sign in the last row (decided by: founder): by mouse, its menu says who is connected and cuts off, which is a second click; the key still cuts off at once.
3. `weavr remote` tells whether a browser is connected.
4. A connection no longer needs a sign to exist, on any operating system.

Sharing with a teammate (view and control, B6) is not covered; WR-UI-10 stays as it is there.

## Consequences

- **With nothing open there is no on-screen sign.** Someone who gets hold of a paired browser with an open login can use the computer without anything showing on its screen. What remains: remote access is off by default, pairing needs a code from the computer, a paired browser can be forgotten, and the status command and an open interface show the connection.
- Remote access also works on Linux and macOS while no interface is open.
- The close reason `no_sign` in the `remote-1` contract is no longer needed; it stays reserved, because older versions may still send it.
- Updated files: `14`, `30`, `60`, and the spec `remote-1`.
