# ADR-0001: An account is optional; local use needs none

- **Status:** Accepted
- **Date:** 2026-12-21
- **Decided by:** Founder
- **Related:** WR-PRD-01, WR-PRD-02, WR-PRD-03, WR-ARC-03

## Context

The first design said, as a release note, that local use would work without an account. But the main promise of the product was questions and answers inside a team, and local terminal management looked like a precondition for it. If the first thing a user meets is a sign-up screen, a developer who only wants to organize terminals leaves.

## Options

1. **An account is mandatory.** One way to use it; every user depends on the server. A needless obstacle and needless data for local use.
2. **An account is optional.** Local use is a complete product on its own; team features open with a login.

## Decision

Option 2. A user without an account uses Weavr as a local terminal session manager without limits, and Weavr does not interfere with what runs in a session. A logged-in user can create a team and share sessions with it.

## Consequences

- The local modules (`session`, `adapter`) know none of the modules that need an account; the path without an account compiles and is tested on its own (WR-TEST-11).
- Without an account no connection to the server is opened. (ADR-0017 adds one exception: the update check, which can be turned off. ADR-0024 adds a second one, only after a yes: the daily count, a few short messages a day to the address of the server, without an identifier.)
- Whether the web client is offered without an account was open (OQ-02, closed since: a later slice).
- Updated files: `00`, `10`, `11`, `13`, `14`.
