# ADR-0002: Platform order — CLI and web, then desktop, mobile last

- **Status:** Accepted
- **Date:** 2026-12-21
- **Decided by:** Founder
- **Related:** WR-PRD-05, WR-PRD-06, WR-ARC-02

## Context

The first design left web and mobile access to a late release and called the desktop "a later option". The goal, though, is that users reach their sessions from a browser, a phone and any computer.

## Options

1. **CLI only at first.** The fastest start, but approval stays tied to the terminal and team features need someone at the computer.
2. **CLI and web together, then desktop, mobile last.** The web takes approval and team management to every device; desktop and mobile offer proven behaviour with a better experience.
3. **Desktop app first.** A good experience, but packaging for three operating systems is expensive before the core contract has settled.

## Decision

Option 2. For now the work is on the CLI and the web. The desktop app for Windows, Linux and macOS comes next to improve the experience. The mobile app (iOS, Android) comes last.

## Consequences

- A new capability is delivered in the CLI and web first; desktop and mobile add no rules.
- The web is written responsive from day one; until the mobile app exists, a phone's browser is enough for the inbox and, if remote approval is on, for approval (WR-UI-06).
- The web moved from a late release in the first design to B3.
- Updated files: `00`, `11`, `14`, `30`.
