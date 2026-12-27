# ADR-0025: Reaching a terminal from a browser is a module of its own

- **Status:** Proposed
- **Date:** 2026-12-27
- **Decided by:** 🟡 waiting for the founder. What the module does was decided spec by spec; this record is only about its place
- **Related:** WR-ARC-02, WR-ARC-03, WR-ARC-09, WR-PRD-01 · ADR-0010, ADR-0016 · `remote-1` to `remote-4`, `conversation-6`

## Context

A new module needs an ADR (`02`, rule 6). `remote-1` proposed the module `remote`, and later specs built on it, but the record was never written, and the table of allowed dependencies in `13` does not have it. `conversation-6` now needs one more: a browser of the owner decides on a teammate's question, so `remote` has to know `conversation`.

## Options

1. **A part of `session`.** The terminals are there. But the work needs the account, the link and the permission rule, and `session` may know no module that needs an account (WR-ARC-03, WR-PRD-01).
2. **A part of `relay`.** The bytes come over its link. But `relay` carries envelopes and knows nothing of what is in them; it would have to know terminals, agents and questions.
3. **A module of its own,** at the end of the chain: it knows the others, and none of them knows it.

For the owner's decisions on questions there are two ways as well: `remote` calls the commands of `conversation`, or `conversation` defines an extension point that `remote` implements. The second hides the direction without changing it, because the browser asks and the inbox answers.

## Decision

Option 3 (🟡).

- `remote` owns remote access, paired browsers, pairing codes and remote streams.
- It knows `protocol`, `identity`, `policy`, `session`, `adapter`, `relay` and `conversation`. `relay` hands it an incoming stream through an extension point.
- **It carries no rule about permission.** `policy` decides whether a browser may do something, and a decision on a question goes through the same gates in `conversation` as one made at the computer (WR-ARC-02).
- What a browser may ask for is a closed list. A new entry comes with a spec.

## Consequences

- There is no cycle, and use without an account does not touch the module.
- `remote` knows more modules than any other. That is the price of standing at the end; if one of them needs something from it, that becomes an event or an extension point.
- In the code it is a part of the local service today, as `conversation` is, and not a package of its own (WR-RS-02). Until that changes, review keeps the direction and not the compiler.
- This opens nothing. Which parts are in a release is decided in their specs and in [`60`](../60-security.md).
- Updated files: `01`, `13`, `adr/README.md`.
