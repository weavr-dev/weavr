# ADR-0005: Sharing is limited by the trio of capability, grant and approval mode

- **Status:** Accepted (principle) · Proposed (details of the catalogue and the approval modes)
- **Date:** 2026-12-21
- **Decided by:** Founder
- **Related:** WR-PRD-04, WR-SEC-01, WR-SEC-03, OQ-13, OQ-15

## Context

The first design covered only questions and answers and left live viewing and control out of scope. The new goal is wider: a teammate can share a session with the team, and the other side can also give the agent work. This puts the question "what exactly can the other side do?" at the centre of the product. A single "share" switch does not answer it.

## Options

1. **One sharing switch.** A session is shared or not. Simple, but asking a question and controlling the terminal hang on the same permission.
2. **Role-based access.** Roles such as "viewer" and "contributor". Familiar, but roles grow over time and it becomes unclear what a role covers.
3. **Capability, grant and approval mode.** Each kind of work is a separate capability; a grant is tied to a person, a session and a time; for each capability it is chosen separately which step needs a person's approval.

## Decision

Option 3.

**The accepted principle (founder, 2026-12-21):**

- Not everything is possible in a shared session.
- Grants decide what is possible; only asking and getting an answer is a different measure from having the agent do work.
- Grants are tied to an approval system.

**The proposed way to apply it (🟡, waiting for the founder's approval):**

- Each kind of work is a separate capability, and no capability opens another by itself.
- Each capability has an approval mode, which decides which requests need the owner's approval.
- A team role gives no access to sessions.

Details of the capability catalogue, approval modes, duration ceilings and team policy are proposed in the `policy` module's specs and become final with the founder's approval.

## Consequences

- The first design's limit "viewing and control are out of scope" is lifted; these capabilities come in a separate step with their own conditions (WR-SEC-13).
- The rule "an ask grant lets you do nothing else" stays and becomes general (WR-SEC-03).
- Every surface calls the same decision point; the permission matrix test runs on every PR (WR-TEST-07).
- Updated files: `00`, `01`, `60`.
