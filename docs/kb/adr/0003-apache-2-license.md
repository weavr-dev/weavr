# ADR-0003: Licence Apache-2.0

- **Status:** Accepted · scope narrowed by ADR-0014
- **Date:** 2026-12-21 (record of the approval in the founder's decision form)
- **Decided by:** Founder
- **Related:** OQ-10, ADR-0014

## Context

The project is developed as open source. MIT and Apache-2.0 were considered.

## Options

1. **MIT.** A short text and few conditions for redistribution; no separate, explicit patent clause.
2. **Apache-2.0.** Sets out the patent rights a contribution needs and the terms of contributing.

## Decision

Option 2. Weavr's own code and project documents are under Apache-2.0. Explicit patent terms are the reason: they suit a core with many contributors and use inside companies. No dual licence and no separate contributor agreement is planned for the first version.

## Consequences

- The licence text is in the repository.
- Who is recorded as the copyright holder is open (OQ-10).
- The licence of every component in a distributed package is recorded separately (`50` → Dependencies).
- Since ADR-0014 this covers the three public repositories; the server and the web client are not published.
